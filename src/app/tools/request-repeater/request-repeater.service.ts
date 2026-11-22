import { Injectable, computed, effect, inject, linkedSignal, signal } from '@angular/core';
import { SettingsService } from '../../core/settings/settings.service';
import { TauriService, toAppError } from '../../core/tauri.service';
import { computeAnomalies } from './anomaly';
import { CurlImport } from './curl-import';
import { REPEATER_STORAGE, loadRepeaterForm, saveRepeaterForm } from './repeater-persistence';
import {
  effectiveHeaders,
  hasErrors,
  processValues,
  splitLines,
  usesValues,
  validateRepeaterForm,
} from './repeater-form';
import {
  DEFAULT_FORM_OPTIONS,
  HttpMethod,
  methodHasBody,
  PLACEHOLDER,
  HeaderRow,
  RepeaterEvent,
  RepeaterFormErrors,
  RepeaterFormOptions,
  RepeaterRequest,
  RepeaterResult,
  RepeaterRow,
  ResultFilter,
  RunSummary,
} from './request-repeater.models';

export interface StatusCounters {
  s2xx: number;
  s3xx: number;
  s4xx: number;
  s5xx: number;
  errors: number;
  cancelled: number;
}

function statusClass(result: RepeaterResult): keyof StatusCounters | null {
  if (result.cancelled) return 'cancelled';
  const s = result.status;
  if (s === null) return 'errors';
  if (s >= 200 && s < 300) return 's2xx';
  if (s >= 300 && s < 400) return 's3xx';
  if (s >= 400 && s < 500) return 's4xx';
  if (s >= 500 && s < 600) return 's5xx';
  return null;
}

/**
 * State + run logic for the Request Repeater. Root-provided so that state (inputs, results and an
 * active run) survives navigating away from the tool (§4.2).
 */
@Injectable({ providedIn: 'root' })
export class RequestRepeaterService {
  private readonly tauri = inject(TauriService);
  private readonly settingsService = inject(SettingsService);
  private readonly storage = inject(REPEATER_STORAGE);

  // ---- Form state ----
  readonly template = signal('');
  readonly method = signal<HttpMethod>('GET');
  /** Body template; kept while a method without a body is selected, but not sent. */
  readonly bodyText = signal('');
  readonly valuesText = signal('');
  readonly options = signal<RepeaterFormOptions>({ ...DEFAULT_FORM_OPTIONS });
  readonly headers = signal<HeaderRow[]>([]);
  readonly optionsCollapsed = signal(true);
  /** Text the user keeps at hand to insert into the URL (e.g. `%2f%2e%2e%2f`). */
  readonly snippet = signal('');
  private nextHeaderId = 1;

  constructor() {
    // Restore the form saved when the app last closed, then save every change (results are not saved).
    const saved = loadRepeaterForm(this.storage);
    if (saved) {
      this.template.set(saved.template);
      this.method.set(saved.method);
      this.bodyText.set(saved.bodyText);
      this.valuesText.set(saved.valuesText);
      this.options.set(saved.options);
      this.headers.set(saved.headers.map((h) => ({ id: this.nextHeaderId++, ...h })));
      this.snippet.set(saved.snippet);
    }
    effect(() =>
      saveRepeaterForm(this.storage, {
        template: this.template(),
        method: this.method(),
        bodyText: this.bodyText(),
        valuesText: this.valuesText(),
        options: this.options(),
        headers: this.headers().map(({ name, value }) => ({ name, value })),
        snippet: this.snippet(),
      }),
    );
  }

  // ---- Run state ----
  readonly rows = signal<RepeaterRow[]>([]);
  readonly running = signal(false);
  readonly cancelling = signal(false);
  readonly runId = signal<string | null>(null);
  readonly summary = signal<RunSummary | null>(null);
  readonly runError = signal<string | null>(null);
  /** Shown after another tool loaded a request into the form (e.g. "Send to Repeater"). */
  readonly importNotice = signal<{ text: string; warnings: string[] } | null>(null);
  readonly selectedIndex = signal<number | null>(null);
  readonly filter = signal<ResultFilter>('all');

  /** Incremented on every run; events from older channels are ignored. */
  private generation = 0;
  private cancelRequested = false;

  // ---- Proxy (from app settings) ----
  readonly proxy = computed(() => this.settingsService.settings().proxy);
  readonly proxyEnabled = computed(() => this.proxy().enabled);

  // ---- Derived form state ----
  readonly processedValues = computed(() => {
    const o = this.options();
    return processValues(this.valuesText(), o.trimValues, o.skipEmpty);
  });
  readonly valueCount = computed(() => this.processedValues().length);

  /** Whether [PLACEHOLDER] is in the URL or (methods with a body) the body; without it a run is one request. */
  readonly usesValues = computed(() => usesValues(this.template(), this.method(), this.bodyText()));

  /** Values panel: folded while the values are unused, unfolded when a placeholder appears. */
  readonly valuesCollapsed = linkedSignal(() => !this.usesValues());

  /** Whether the last started run substituted values (false: a single plain request). */
  readonly runUsesValues = signal(true);

  readonly errors = computed<RepeaterFormErrors>(() =>
    validateRepeaterForm({
      template: this.template(),
      method: this.method(),
      body: this.bodyText(),
      valueCount: this.valueCount(),
      options: this.options(),
      headers: this.headers(),
    }),
  );
  readonly isValid = computed(() => !hasErrors(this.errors()));
  readonly canRun = computed(() => this.isValid() && !this.running());

  // ---- Derived results ----
  readonly total = computed(() => this.rows().length);
  readonly completed = computed(() => this.rows().filter((r) => r.status === 'done').length);
  readonly progress = computed(() => {
    const total = this.total();
    return total === 0 ? 0 : Math.round((this.completed() / total) * 100);
  });
  readonly counters = computed<StatusCounters>(() => {
    const c: StatusCounters = { s2xx: 0, s3xx: 0, s4xx: 0, s5xx: 0, errors: 0, cancelled: 0 };
    for (const row of this.rows()) {
      if (row.result) {
        const k = statusClass(row.result);
        if (k) c[k]++;
      }
    }
    return c;
  });
  readonly anomalies = computed(() => computeAnomalies(this.rows()));
  readonly hasResults = computed(() => this.rows().length > 0);
  readonly canClear = computed(() => this.hasResults() && !this.running());

  readonly filteredRows = computed(() => {
    const rows = this.rows();
    const filter = this.filter();
    if (filter === 'all') {
      return rows;
    }
    if (filter === 'anomalies') {
      const set = this.anomalies();
      return rows.filter((r) => set.has(r.index));
    }
    if (filter === 'errors') {
      return rows.filter((r) => r.result !== null && (r.result.error !== null || r.result.cancelled));
    }
    const min = Number(filter[0]) * 100;
    return rows.filter(
      (r) => r.result !== null && r.result.status !== null && r.result.status >= min && r.result.status < min + 100,
    );
  });

  readonly selectedRow = computed(() => {
    const i = this.selectedIndex();
    return i === null ? null : (this.rows()[i] ?? null);
  });

  // ---- Form mutators ----
  patchOptions(patch: Partial<RepeaterFormOptions>): void {
    this.options.update((o) => ({ ...o, ...patch }));
  }

  addHeader(): void {
    const id = this.nextHeaderId++;
    this.headers.update((h) => [...h, { id, name: '', value: '' }]);
  }

  updateHeader(id: number, patch: Partial<Omit<HeaderRow, 'id'>>): void {
    this.headers.update((h) => h.map((row) => (row.id === id ? { ...row, ...patch } : row)));
  }

  removeHeader(id: number): void {
    this.headers.update((h) => h.filter((row) => row.id !== id));
  }

  /**
   * Fills the form from a parsed curl command: replaces the URL template and the custom headers,
   * and applies the options the command sets. Values and results are left alone.
   */
  /** Loads imported inputs into the form; does nothing (returns false) while a run is going. */
  applyCurlImport(imp: CurlImport): boolean {
    if (this.running()) {
      return false;
    }
    this.template.set(imp.url);
    this.method.set(imp.method);
    this.bodyText.set(imp.body ?? '');
    this.headers.set(imp.headers.map((h) => ({ id: this.nextHeaderId++, name: h.name, value: h.value })));
    this.patchOptions(imp.options);
    return true;
  }

  /** {@link applyCurlImport} from another tool, with a notice naming where it came from. */
  importFrom(imp: CurlImport, source: string): boolean {
    if (!this.applyCurlImport(imp)) return false;
    this.importNotice.set({ text: `Loaded ${imp.method} ${imp.url} from ${source}.`, warnings: imp.warnings });
    return true;
  }

  /**
   * Replaces the text between `start` and `end` (the input's selection) of the URL template or the
   * body with [PLACEHOLDER]; with no selection known, appends it. Returns the caret position just
   * after the inserted placeholder.
   */
  insertPlaceholder(start: number | null, end: number | null, field: 'template' | 'body' = 'template'): number {
    return this.insertText(PLACEHOLDER, start, end, field);
  }

  /** Same as {@link insertPlaceholder}, for any text (e.g. the snippet input). */
  insertText(insert: string, start: number | null, end: number | null, field: 'template' | 'body' = 'template'): number {
    const target = field === 'body' ? this.bodyText : this.template;
    const text = target();
    const from = start === null ? text.length : Math.max(0, Math.min(start, text.length));
    const to = end === null ? from : Math.max(from, Math.min(end, text.length));
    target.set(text.slice(0, from) + insert + text.slice(to));
    return from + insert.length;
  }

  /** Spec helper: same processing as the backend (strip \r, split \n, trim, skip empty). */
  processValues(text: string, trim: boolean, skipEmpty: boolean): string[] {
    return processValues(text, trim, skipEmpty);
  }

  /** Current per-field validation errors. */
  validate(): RepeaterFormErrors {
    return this.errors();
  }

  // ---- Run lifecycle ----
  async run(): Promise<void> {
    if (!this.canRun()) {
      return;
    }
    const o = this.options();
    const templated = this.usesValues();
    // Without a placeholder the backend sends one request (index 0, empty value).
    const values = templated ? this.processedValues() : [''];
    const generation = ++this.generation;

    this.rows.set(values.map((value, index) => ({ index, value, status: 'pending', result: null })));
    this.runUsesValues.set(templated);
    this.summary.set(null);
    this.runError.set(null);
    this.selectedIndex.set(null);
    this.runId.set(null);
    this.cancelling.set(false);
    this.cancelRequested = false;
    this.running.set(true);

    const request: RepeaterRequest = {
      urlTemplate: this.template().trim(),
      method: this.method(),
      bodyTemplate: methodHasBody(this.method()) && this.bodyText() !== '' ? this.bodyText() : null,
      values: splitLines(this.valuesText()),
      options: {
        concurrency: o.concurrency ?? 5,
        delayMs: o.delayMs ?? 0,
        timeoutSecs: o.timeoutSecs ?? 10,
        urlEncode: o.urlEncode,
        trimValues: o.trimValues,
        skipEmpty: o.skipEmpty,
        followRedirects: o.followRedirects,
        acceptInvalidCerts: o.acceptInvalidCerts || this.proxyEnabled(),
        headers: effectiveHeaders(this.headers()),
      },
    };

    const channel = this.tauri.createChannel<RepeaterEvent>((event) => {
      if (generation === this.generation) {
        this.handleEvent(event);
      }
    });

    try {
      const id = await this.tauri.invoke<string>('repeater_run', { req: request, onEvent: channel });
      if (generation !== this.generation) {
        return;
      }
      this.runId.set(id);
      if (this.cancelRequested && this.running()) {
        await this.cancel();
      }
    } catch (e) {
      if (generation !== this.generation) {
        return;
      }
      this.runError.set(toAppError(e).message);
      this.rows.set([]);
      this.running.set(false);
      this.cancelling.set(false);
    }
  }

  async cancel(): Promise<void> {
    if (!this.running()) {
      return;
    }
    this.cancelling.set(true);
    const id = this.runId();
    if (id === null) {
      // invoke has not resolved yet; cancel as soon as we know the run id.
      this.cancelRequested = true;
      return;
    }
    try {
      await this.tauri.invoke<void>('repeater_cancel', { runId: id });
    } catch (e) {
      this.runError.set(toAppError(e).message);
      this.cancelling.set(false);
    }
  }

  clearResults(): void {
    if (this.running()) {
      return;
    }
    this.rows.set([]);
    this.summary.set(null);
    this.runError.set(null);
    this.selectedIndex.set(null);
    this.runId.set(null);
  }

  select(index: number | null): void {
    this.selectedIndex.set(index);
  }

  private handleEvent(event: RepeaterEvent): void {
    switch (event.type) {
      case 'started':
        this.updateRow(event.index, (row) =>
          row.status === 'pending' ? { ...row, status: 'running' } : row,
        );
        break;
      case 'finished':
        this.updateRow(event.index, (row) => ({ ...row, status: 'done', result: event.result }));
        break;
      case 'done':
        this.summary.set(event.summary);
        this.running.set(false);
        this.cancelling.set(false);
        this.cancelRequested = false;
        break;
    }
  }

  /** Replaces the row at `index` (immutably) — safe for out-of-order events. */
  private updateRow(index: number, fn: (row: RepeaterRow) => RepeaterRow): void {
    this.rows.update((rows) => {
      if (!Number.isInteger(index) || index < 0 || index >= rows.length) {
        return rows;
      }
      // Rows are kept in index order; fall back to a search should that ever not hold.
      const pos = rows[index].index === index ? index : rows.findIndex((r) => r.index === index);
      if (pos < 0) {
        return rows;
      }
      const updated = fn(rows[pos]);
      if (updated === rows[pos]) {
        return rows;
      }
      const next = rows.slice();
      next[pos] = updated;
      return next;
    });
  }
}
