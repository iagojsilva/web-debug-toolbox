import { TestBed } from '@angular/core/testing';
import { SettingsService } from '../../core/settings/settings.service';
import { TauriService } from '../../core/tauri.service';
import { parseCurl } from './curl-import';
import { RepeaterEvent, RepeaterRequest, RepeaterResult } from './request-repeater.models';
import { VALUES_REQUIRED } from './repeater-form';
import { REPEATER_FORM_KEY, REPEATER_STORAGE } from './repeater-persistence';
import { memoryStorage } from './repeater-persistence.spec';
import { RequestRepeaterService } from './request-repeater.service';

function result(value: string, status: number | null, extra: Partial<RepeaterResult> = {}): RepeaterResult {
  return {
    value,
    method: 'GET',
    url: `https://example.com/${value}`,
    requestBody: null,
    finalUrl: `https://example.com/${value}`,
    status,
    durationMs: 10,
    sizeBytes: 100,
    contentType: 'text/plain',
    requestHeaders: [],
    responseHeaders: [],
    body: 'ok',
    isBinary: false,
    truncated: false,
    error: status === null ? 'connection refused' : null,
    cancelled: false,
    ...extra,
  };
}

describe('RequestRepeaterService', () => {
  let service: RequestRepeaterService;
  let storage: Storage;
  let invoke: jasmine.Spy;
  let onMessage: ((m: RepeaterEvent) => void) | undefined;
  const fakeChannel = { id: 'fake-channel' };

  beforeEach(() => {
    onMessage = undefined;
    invoke = jasmine.createSpy('invoke').and.callFake((cmd: string) => {
      switch (cmd) {
        case 'repeater_run':
          return Promise.resolve('run-1');
        case 'repeater_cancel':
          return Promise.resolve(undefined);
        default:
          return Promise.reject({ kind: 'internal', message: `unexpected ${cmd}` });
      }
    });
    const tauriMock = {
      invoke,
      createChannel: jasmine.createSpy('createChannel').and.callFake((cb: (m: RepeaterEvent) => void) => {
        onMessage = cb;
        return fakeChannel;
      }),
    };

    storage = memoryStorage();
    TestBed.configureTestingModule({
      providers: [
        { provide: TauriService, useValue: tauriMock },
        { provide: REPEATER_STORAGE, useFactory: () => storage },
      ],
    });
    service = TestBed.inject(RequestRepeaterService);
  });

  function fillValidForm(values = 'a\nb\nc'): void {
    service.template.set('https://example.com/[PLACEHOLDER]');
    service.valuesText.set(values);
  }

  describe('processValues', () => {
    it('strips \\r, splits on \\n, trims and skips empty lines', () => {
      expect(service.processValues(' a \r\n\r\nb\n', true, true)).toEqual(['a', 'b']);
    });

    it('keeps whitespace and empty lines when trim/skip are off', () => {
      expect(service.processValues(' a \r\n\r\nb', false, false)).toEqual([' a ', '', 'b']);
    });

    it('skips lines that become empty after trimming', () => {
      expect(service.processValues('a\n   \nb', true, true)).toEqual(['a', 'b']);
      expect(service.processValues('a\n   \nb', false, true)).toEqual(['a', '   ', 'b']);
    });

    it('updates the live counter with the options', () => {
      service.valuesText.set('a\n\nb\n');
      expect(service.valueCount()).toBe(2);
      service.patchOptions({ skipEmpty: false });
      expect(service.valueCount()).toBe(4);
    });
  });

  describe('validation', () => {
    it('is valid with a correct template and values', () => {
      fillValidForm();
      expect(service.isValid()).toBeTrue();
      expect(service.canRun()).toBeTrue();
    });

    it('requires a template', () => {
      service.valuesText.set('a');
      expect(service.validate().template).toBe('URL template is required');
      expect(service.canRun()).toBeFalse();
    });

    it('does not require [PLACEHOLDER] (matched case-sensitively)', () => {
      service.template.set('https://example.com/[placeholder]');
      expect(service.usesValues()).toBeFalse();
      expect(service.validate().template).toBeUndefined();
      expect(service.validate().values).toBeUndefined();
      expect(service.canRun()).toBeTrue();
    });

    it('requires an absolute http/https URL', () => {
      service.valuesText.set('a');
      service.template.set('/relative/[PLACEHOLDER]');
      expect(service.validate().template).toContain('absolute');
      service.template.set('ftp://example.com/[PLACEHOLDER]');
      expect(service.validate().template).toContain('absolute');
      service.template.set('http://[PLACEHOLDER].example.com/');
      expect(service.validate().template).toBeUndefined();
    });

    it('requires at least one value after processing', () => {
      service.template.set('https://example.com/[PLACEHOLDER]');
      service.valuesText.set('\n   \n');
      expect(service.validate().values).toBe(VALUES_REQUIRED);
      expect(service.canRun()).toBeFalse();
    });

    it('rejects more than 1,000 values', () => {
      service.template.set('https://example.com/[PLACEHOLDER]');
      const lines = Array.from({ length: 1001 }, (_, i) => `v${i}`);
      service.valuesText.set(lines.join('\n'));
      expect(service.validate().values).toBe('Maximum 1,000 values per run');
      expect(service.canRun()).toBeFalse();

      service.valuesText.set(lines.slice(0, 1000).join('\n'));
      expect(service.validate().values).toBeUndefined();
    });

    it('checks option ranges', () => {
      fillValidForm();
      service.patchOptions({ concurrency: 0 });
      expect(service.validate().concurrency).toBeDefined();
      service.patchOptions({ concurrency: 51 });
      expect(service.validate().concurrency).toBeDefined();
      service.patchOptions({ concurrency: 50, delayMs: 60001 });
      expect(service.validate().concurrency).toBeUndefined();
      expect(service.validate().delayMs).toBeDefined();
      service.patchOptions({ delayMs: 0, timeoutSecs: 0 });
      expect(service.validate().delayMs).toBeUndefined();
      expect(service.validate().timeoutSecs).toBeDefined();
      service.patchOptions({ timeoutSecs: null });
      expect(service.validate().timeoutSecs).toBeDefined();
      service.patchOptions({ timeoutSecs: 300 });
      expect(service.isValid()).toBeTrue();
    });

    it('validates header names and values, ignoring rows with an empty name', () => {
      fillValidForm();
      service.addHeader();
      const id = service.headers()[0].id;

      service.updateHeader(id, { name: '', value: 'anything\r\n' });
      expect(service.isValid()).toBeTrue();

      service.updateHeader(id, { name: 'Bad Name', value: 'x' });
      expect(service.validate().headers[id]).toBe('Invalid header name');

      service.updateHeader(id, { name: 'X-Test', value: 'line1\nline2' });
      expect(service.validate().headers[id]).toContain('CR or LF');

      service.updateHeader(id, { name: 'X-Test', value: 'fine' });
      expect(service.isValid()).toBeTrue();
    });

    it('cannot run while a run is in progress', async () => {
      fillValidForm();
      await service.run();
      expect(service.running()).toBeTrue();
      expect(service.isValid()).toBeTrue();
      expect(service.canRun()).toBeFalse();
    });
  });

  describe('run', () => {
    it('sends the request through the channel and creates pending rows', async () => {
      fillValidForm(' a \r\nb\n\nc\n');
      service.addHeader();
      service.updateHeader(service.headers()[0].id, { name: ' X-Api ', value: 'k' });
      service.addHeader(); // empty name -> ignored

      await service.run();

      expect(invoke).toHaveBeenCalledWith('repeater_run', jasmine.any(Object));
      const args = invoke.calls.mostRecent().args[1] as { req: RepeaterRequest; onEvent: unknown };
      expect(args.onEvent).toBe(fakeChannel);
      expect(args.req.urlTemplate).toBe('https://example.com/[PLACEHOLDER]');
      expect(args.req.values).toEqual([' a ', 'b', '', 'c', '']);
      expect(args.req.options.headers).toEqual([{ name: 'X-Api', value: 'k' }]);
      expect(args.req.options.concurrency).toBe(5);

      expect(service.runId()).toBe('run-1');
      expect(service.running()).toBeTrue();
      expect(service.rows().map((r) => r.value)).toEqual(['a', 'b', 'c']);
      expect(service.rows().every((r) => r.status === 'pending')).toBeTrue();
    });

    it('places out-of-order finished events by index', async () => {
      fillValidForm('a\nb\nc');
      await service.run();
      expect(onMessage).toBeDefined();
      const emit = onMessage!;

      emit({ type: 'started', index: 0 });
      emit({ type: 'started', index: 1 });
      emit({ type: 'started', index: 2 });
      expect(service.rows().map((r) => r.status)).toEqual(['running', 'running', 'running']);

      emit({ type: 'finished', index: 2, result: result('c', 500) });
      expect(service.rows()[2].status).toBe('done');
      expect(service.rows()[2].result?.status).toBe(500);
      expect(service.rows()[0].result).toBeNull();
      expect(service.completed()).toBe(1);

      emit({ type: 'finished', index: 0, result: result('a', 200) });
      emit({ type: 'finished', index: 1, result: result('b', null) });

      const rows = service.rows();
      expect(rows.map((r) => r.index)).toEqual([0, 1, 2]);
      expect(rows.map((r) => r.result?.value)).toEqual(['a', 'b', 'c']);
      expect(rows.map((r) => r.result?.status ?? null)).toEqual([200, null, 500]);
      expect(service.completed()).toBe(3);
      expect(service.progress()).toBe(100);
      expect(service.counters()).toEqual({ s2xx: 1, s3xx: 0, s4xx: 0, s5xx: 1, errors: 1, cancelled: 0 });

      emit({ type: 'done', summary: { total: 3, ok: 2, errors: 1, cancelled: 0, durationMs: 42 } });
      expect(service.running()).toBeFalse();
      expect(service.summary()?.durationMs).toBe(42);
      expect(service.canClear()).toBeTrue();
    });

    it('ignores events with an out-of-range index', async () => {
      fillValidForm('a');
      await service.run();
      onMessage!({ type: 'finished', index: 5, result: result('zz', 200) });
      expect(service.rows().length).toBe(1);
      expect(service.rows()[0].result).toBeNull();
    });

    it('filters rows by status class, errors and anomalies', async () => {
      fillValidForm('a\nb\nc\nd');
      await service.run();
      const emit = onMessage!;
      emit({ type: 'finished', index: 0, result: result('a', 200) });
      emit({ type: 'finished', index: 1, result: result('b', 200) });
      emit({ type: 'finished', index: 2, result: result('c', 404) });
      emit({ type: 'finished', index: 3, result: result('d', null) });

      service.filter.set('2xx');
      expect(service.filteredRows().map((r) => r.index)).toEqual([0, 1]);
      service.filter.set('4xx');
      expect(service.filteredRows().map((r) => r.index)).toEqual([2]);
      service.filter.set('errors');
      expect(service.filteredRows().map((r) => r.index)).toEqual([3]);
      service.filter.set('anomalies');
      expect(service.filteredRows().map((r) => r.index)).toEqual([2, 3]);
      service.filter.set('all');
      expect(service.filteredRows().length).toBe(4);
    });

    it('shows the backend error and resets the running state when invoke fails', async () => {
      fillValidForm();
      invoke.and.callFake(() => Promise.reject({ kind: 'validation', message: 'a run is already active' }));
      await service.run();
      expect(service.running()).toBeFalse();
      expect(service.runError()).toBe('a run is already active');
      expect(service.rows().length).toBe(0);
    });

    it('cancel invokes repeater_cancel with the run id', async () => {
      fillValidForm();
      await service.run();
      await service.cancel();
      expect(invoke).toHaveBeenCalledWith('repeater_cancel', { runId: 'run-1' });
      expect(service.cancelling()).toBeTrue();

      onMessage!({ type: 'done', summary: { total: 3, ok: 0, errors: 0, cancelled: 3, durationMs: 5 } });
      expect(service.running()).toBeFalse();
      expect(service.cancelling()).toBeFalse();
    });

    it('clearResults resets results but keeps the form', async () => {
      fillValidForm();
      await service.run();
      service.clearResults(); // ignored while running
      expect(service.rows().length).toBe(3);

      onMessage!({ type: 'done', summary: { total: 3, ok: 0, errors: 0, cancelled: 0, durationMs: 1 } });
      service.select(1);
      service.clearResults();
      expect(service.rows().length).toBe(0);
      expect(service.summary()).toBeNull();
      expect(service.selectedIndex()).toBeNull();
      expect(service.template()).toBe('https://example.com/[PLACEHOLDER]');
    });
  });

  describe('other methods', () => {
    it('sends the body for PUT and PATCH but not for HEAD and OPTIONS', async () => {
      service.template.set('https://example.com/items');
      service.bodyText.set('id=[PLACEHOLDER]');
      service.valuesText.set('7');
      for (const [m, sends] of [['PUT', true], ['PATCH', true], ['HEAD', false], ['OPTIONS', false]] as const) {
        service.method.set(m);
        expect(service.usesValues()).withContext(m).toBe(sends);
      }
      service.method.set('PATCH');
      await service.run();
      const req = invoke.calls.all().find((c) => c.args[0] === 'repeater_run')!.args[1].req as RepeaterRequest;
      expect(req.method).toBe('PATCH');
      expect(req.bodyTemplate).toBe('id=[PLACEHOLDER]');
    });
  });

  describe('DELETE', () => {
    it('sends the method and body, with the body placeholder counting', async () => {
      service.template.set('https://example.com/items');
      service.method.set('DELETE');
      service.bodyText.set('id=[PLACEHOLDER]');
      service.valuesText.set('7');
      expect(service.usesValues()).toBeTrue();
      await service.run();
      const req = invoke.calls.all().find((c) => c.args[0] === 'repeater_run')!.args[1].req as RepeaterRequest;
      expect(req.method).toBe('DELETE');
      expect(req.bodyTemplate).toBe('id=[PLACEHOLDER]');
    });
  });

  describe('POST', () => {
    it('sends the method and body template', async () => {
      service.template.set('https://example.com/login');
      service.method.set('POST');
      service.bodyText.set('user=admin&pass=[PLACEHOLDER]');
      service.valuesText.set('a');
      expect(service.canRun()).toBeTrue();
      await service.run();
      const req = invoke.calls.all().find((c) => c.args[0] === 'repeater_run')!.args[1].req as RepeaterRequest;
      expect(req.method).toBe('POST');
      expect(req.bodyTemplate).toBe('user=admin&pass=[PLACEHOLDER]');
      expect(req.urlTemplate).toBe('https://example.com/login');
    });

    it('accepts the placeholder in the body only, and requires it somewhere', () => {
      service.template.set('https://example.com/login');
      service.valuesText.set('a');
      service.method.set('POST');
      service.bodyText.set('static');
      expect(service.usesValues()).toBeFalse();
      service.bodyText.set('x=[PLACEHOLDER]');
      expect(service.usesValues()).toBeTrue();
      // The body's placeholder only counts for POST.
      service.method.set('GET');
      expect(service.usesValues()).toBeFalse();
    });

    it('does not send the body for GET or when empty', async () => {
      service.template.set('https://example.com/[PLACEHOLDER]');
      service.bodyText.set('leftover');
      service.valuesText.set('a');
      await service.run();
      let req = invoke.calls.mostRecent().args[1].req as RepeaterRequest;
      expect(req.method).toBe('GET');
      expect(req.bodyTemplate).toBeNull();

      onMessage!({ type: 'done', summary: { total: 1, ok: 0, errors: 0, cancelled: 0, durationMs: 1 } });
      await Promise.resolve();
      service.method.set('POST');
      service.bodyText.set('');
      await service.run();
      req = invoke.calls.all().filter((c) => c.args[0] === 'repeater_run').pop()!.args[1].req as RepeaterRequest;
      expect(req.method).toBe('POST');
      expect(req.bodyTemplate).toBeNull();
    });

    it('rejects bodies over 1 MiB', () => {
      service.method.set('POST');
      service.bodyText.set('[PLACEHOLDER]' + 'x'.repeat(1_048_576));
      expect(service.errors().body).toBe('Request body must be at most 1 MiB');
    });

    it('inserts the placeholder into the body', () => {
      service.bodyText.set('a=&b=2');
      const caret = service.insertPlaceholder(2, 2, 'body');
      expect(service.bodyText()).toBe('a=[PLACEHOLDER]&b=2');
      expect(caret).toBe(2 + '[PLACEHOLDER]'.length);
      expect(service.template()).toBe('');
    });

    it('imports method and body from cURL', () => {
      service.applyCurlImport(parseCurl(`curl -d 'u=[PLACEHOLDER]' https://x.test/login`));
      expect(service.method()).toBe('POST');
      expect(service.bodyText()).toBe('u=[PLACEHOLDER]');
      service.applyCurlImport(parseCurl(`curl https://x.test/[PLACEHOLDER]`));
      expect(service.method()).toBe('GET');
      expect(service.bodyText()).toBe('');
    });
  });

  describe('without [PLACEHOLDER]', () => {
    it('runs a single request with no values, and ignores any values', async () => {
      service.template.set('https://example.com/health');
      expect(service.canRun()).toBeTrue();
      service.valuesText.set('a\nb');
      expect(service.validate().values).toBeUndefined();
      await service.run();
      expect(service.rows()).toEqual([{ index: 0, value: '', status: 'pending', result: null }]);
      expect(service.runUsesValues()).toBeFalse();
    });

    it('ignores more than 1,000 values too', () => {
      service.template.set('https://example.com/');
      service.valuesText.set(Array.from({ length: 1001 }, (_, i) => `v${i}`).join('\n'));
      expect(service.canRun()).toBeTrue();
    });

    it('folds the values panel while unused and unfolds it when a placeholder appears', () => {
      expect(service.valuesCollapsed()).toBeTrue();
      service.template.set('https://example.com/');
      expect(service.valuesCollapsed()).toBeTrue();
      service.insertPlaceholder(null, null);
      expect(service.valuesCollapsed()).toBeFalse();
      // The user can still fold it; removing the placeholder folds it again.
      service.valuesCollapsed.set(true);
      service.valuesCollapsed.set(false);
      service.template.set('https://example.com/');
      expect(service.valuesCollapsed()).toBeTrue();
    });

    it('marks runs that substitute values', async () => {
      fillValidForm('a');
      await service.run();
      expect(service.runUsesValues()).toBeTrue();
      expect(service.rows().map((r) => r.value)).toEqual(['a']);
    });
  });

  describe('persistence', () => {
    it('defaults to URL encoding off', () => {
      expect(service.options().urlEncode).toBeFalse();
    });

    it('saves the form (not the results) and restores it in a new service', () => {
      service.template.set('https://x.test/[PLACEHOLDER]');
      service.method.set('POST');
      service.bodyText.set('a=[PLACEHOLDER]');
      service.valuesText.set('1\n2');
      service.patchOptions({ urlEncode: true, concurrency: 7 });
      service.addHeader();
      service.updateHeader(service.headers()[0].id, { name: 'Cookie', value: 's=1' });
      service.snippet.set('%2f%2e%2e%2f');
      TestBed.tick();
      expect(JSON.parse(storage.getItem(REPEATER_FORM_KEY)!).template).toBe('https://x.test/[PLACEHOLDER]');

      TestBed.resetTestingModule();
      TestBed.configureTestingModule({
        providers: [
          { provide: TauriService, useValue: { invoke, createChannel: () => fakeChannel } },
          { provide: REPEATER_STORAGE, useValue: storage },
        ],
      });
      const restored = TestBed.inject(RequestRepeaterService);
      expect(restored.template()).toBe('https://x.test/[PLACEHOLDER]');
      expect(restored.method()).toBe('POST');
      expect(restored.bodyText()).toBe('a=[PLACEHOLDER]');
      expect(restored.valuesText()).toBe('1\n2');
      expect(restored.options().urlEncode).toBeTrue();
      expect(restored.options().concurrency).toBe(7);
      expect(restored.headers().map(({ name, value }) => ({ name, value }))).toEqual([{ name: 'Cookie', value: 's=1' }]);
      expect(restored.snippet()).toBe('%2f%2e%2e%2f');
      expect(restored.rows()).toEqual([]);
      // Restored header rows get fresh, unique ids.
      restored.addHeader();
      expect(new Set(restored.headers().map((h) => h.id)).size).toBe(2);
    });
  });

  describe('insertText', () => {
    it('inserts any text at the caret, replacing the selection', () => {
      service.template.set('https://x.test/a/b');
      const caret = service.insertText('%2f%2e%2e%2f', 16, 17);
      // Characters 16-17 are the "/" between a and b: it is replaced.
      expect(service.template()).toBe('https://x.test/a%2f%2e%2e%2fb');
      expect(caret).toBe(16 + 12);
      service.insertText('X', null, null);
      expect(service.template()).toBe('https://x.test/a%2f%2e%2e%2fbX');
    });
  });

  describe('insertPlaceholder', () => {
    it('inserts at the caret and returns the caret position after it', () => {
      service.template.set('https://x.test/items/');
      const caret = service.insertPlaceholder(21, 21);
      expect(service.template()).toBe('https://x.test/items/[PLACEHOLDER]');
      expect(caret).toBe(21 + '[PLACEHOLDER]'.length);
    });

    it('replaces the selected text', () => {
      service.template.set('https://x.test/items/123?a=1');
      service.insertPlaceholder(21, 24);
      expect(service.template()).toBe('https://x.test/items/[PLACEHOLDER]?a=1');
    });

    it('appends when there is no known selection and clamps out-of-range positions', () => {
      service.template.set('https://x.test/');
      service.insertPlaceholder(null, null);
      expect(service.template()).toBe('https://x.test/[PLACEHOLDER]');
      service.template.set('ab');
      expect(service.insertPlaceholder(10, 20)).toBe(2 + '[PLACEHOLDER]'.length);
      expect(service.template()).toBe('ab[PLACEHOLDER]');
    });

    it('works on an empty template', () => {
      service.insertPlaceholder(0, 0);
      expect(service.template()).toBe('[PLACEHOLDER]');
    });
  });

  describe('applyCurlImport', () => {
    it('replaces template and headers, patches options and keeps values', () => {
      service.valuesText.set('a\nb');
      service.addHeader();
      service.applyCurlImport(
        parseCurl(`curl -k -H 'X-A: 1' -b 's=1' 'https://x.test/[PLACEHOLDER]'`),
      );
      expect(service.template()).toBe('https://x.test/[PLACEHOLDER]');
      expect(service.headers().map((h) => [h.name, h.value])).toEqual([
        ['X-A', '1'],
        ['Cookie', 's=1'],
      ]);
      expect(new Set(service.headers().map((h) => h.id)).size).toBe(2);
      expect(service.options().acceptInvalidCerts).toBeTrue();
      expect(service.options().followRedirects).toBeFalse();
      expect(service.options().concurrency).toBe(5);
      expect(service.optionsCollapsed()).toBeTrue();
      expect(service.valuesText()).toBe('a\nb');
      expect(service.canRun()).toBeTrue();
    });

    it('does nothing while a run is active', async () => {
      fillValidForm();
      await service.run();
      service.applyCurlImport(parseCurl('curl https://other.test/[PLACEHOLDER]'));
      expect(service.template()).toBe('https://example.com/[PLACEHOLDER]');
    });
  });

  describe('proxy', () => {
    it('forces acceptInvalidCerts when the proxy is enabled', async () => {
      TestBed.inject(SettingsService).settings.set({ proxy: { enabled: true, url: 'http://127.0.0.1:8080' } });
      fillValidForm();
      expect(service.proxyEnabled()).toBeTrue();
      await service.run();
      const args = invoke.calls.mostRecent().args[1] as { req: RepeaterRequest };
      expect(args.req.options.acceptInvalidCerts).toBeTrue();
    });
  });
});
