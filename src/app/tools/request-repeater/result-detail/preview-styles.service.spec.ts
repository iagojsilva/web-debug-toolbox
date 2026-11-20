import { TestBed } from '@angular/core/testing';
import { TauriService } from '../../../core/tauri.service';
import { FetchedStylesheet } from '../request-repeater.models';
import { PreviewStylesService } from './preview-styles.service';

describe('PreviewStylesService', () => {
  let service: PreviewStylesService;
  let invoke: jasmine.Spy;

  beforeEach(() => {
    invoke = jasmine.createSpy('invoke').and.callFake((_cmd: string, args: { req: { urls: string[] } }) =>
      Promise.resolve(
        args.req.urls.map<FetchedStylesheet>((url) =>
          url.includes('bad') ? { url, css: null, error: 'HTTP 404' } : { url, css: `/* ${url} */`, error: null },
        ),
      ),
    );
    TestBed.configureTestingModule({ providers: [{ provide: TauriService, useValue: { invoke } }] });
    service = TestBed.inject(PreviewStylesService);
  });

  it('returns sheets in request order and sends headers and the TLS option', async () => {
    const headers = [{ name: 'Cookie', value: 's=1' }];
    const out = await service.load(['https://a.test/1.css', 'https://a.test/2.css'], headers, true);
    expect(out.map((s) => s.css)).toEqual(['/* https://a.test/1.css */', '/* https://a.test/2.css */']);
    expect(invoke).toHaveBeenCalledOnceWith('repeater_fetch_stylesheets', {
      req: { urls: ['https://a.test/1.css', 'https://a.test/2.css'], headers, acceptInvalidCerts: true },
    });
  });

  it('fetches each stylesheet only once for the same headers', async () => {
    await service.load(['https://a.test/1.css'], [], false);
    await service.load(['https://a.test/1.css', 'https://a.test/2.css'], [], false);
    expect(invoke).toHaveBeenCalledTimes(2);
    expect(invoke.calls.mostRecent().args[1].req.urls).toEqual(['https://a.test/2.css']);

    await service.load(['https://a.test/1.css'], [{ name: 'Cookie', value: 'other' }], false);
    expect(invoke).toHaveBeenCalledTimes(3);
  });

  it('retries stylesheets that failed', async () => {
    const first = await service.load(['https://a.test/bad.css'], [], false);
    expect(first[0].error).toBe('HTTP 404');
    await service.load(['https://a.test/bad.css'], [], false);
    expect(invoke).toHaveBeenCalledTimes(2);
  });

  it('turns a backend error into per-sheet errors instead of rejecting', async () => {
    invoke.and.returnValue(Promise.reject({ kind: 'validation', message: 'nope' }));
    const out = await service.load(['https://a.test/1.css'], [], false);
    expect(out).toEqual([{ url: 'https://a.test/1.css', css: null, error: 'nope' }]);
  });
});
