import { Component, computed, inject, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { ButtonModule } from 'primeng/button';
import { CheckboxModule } from 'primeng/checkbox';
import { DialogModule } from 'primeng/dialog';
import { InputNumberModule } from 'primeng/inputnumber';
import { InputTextModule } from 'primeng/inputtext';
import { MessageModule } from 'primeng/message';
import { PanelModule } from 'primeng/panel';
import { ProgressBarModule } from 'primeng/progressbar';
import { ProgressSpinnerModule } from 'primeng/progressspinner';
import { SelectModule } from 'primeng/select';
import { SelectButtonModule } from 'primeng/selectbutton';
import { SplitterModule } from 'primeng/splitter';
import { TableModule } from 'primeng/table';
import { TagModule } from 'primeng/tag';
import { TextareaModule } from 'primeng/textarea';
import { TooltipModule } from 'primeng/tooltip';
import { TOOLS } from '../../core/tool-registry';
import { CurlImport, CurlParseError, parseCurl } from './curl-import';
import { formatElapsed, formatSize, mediaType, statusLabel, statusSeverity } from './format';
import { VALUES_REQUIRED } from './repeater-form';
import {
  FORM_CONTENT_TYPE,
  HTTP_METHODS,
  HttpMethod,
  methodHasBody,
  PLACEHOLDER,
  RepeaterRow,
  ResultFilter,
} from './request-repeater.models';
import { RequestRepeaterService } from './request-repeater.service';
import { ResultDetailComponent } from './result-detail/result-detail.component';

const TOOL_ID = 'request-repeater';

/** Above this many rows the results table switches to virtual scrolling (§9). */
const VIRTUAL_SCROLL_THRESHOLD = 200;

@Component({
  selector: 'app-request-repeater',
  imports: [
    FormsModule,
    ButtonModule,
    CheckboxModule,
    DialogModule,
    InputNumberModule,
    InputTextModule,
    MessageModule,
    PanelModule,
    ProgressBarModule,
    ProgressSpinnerModule,
    SelectModule,
    SelectButtonModule,
    SplitterModule,
    TableModule,
    TagModule,
    TextareaModule,
    TooltipModule,
    ResultDetailComponent,
  ],
  templateUrl: './request-repeater.component.html',
  styleUrl: './request-repeater.component.scss',
})
export class RequestRepeaterComponent {
  readonly svc = inject(RequestRepeaterService);

  readonly tool = TOOLS.find((t) => t.id === TOOL_ID);
  readonly toolName = this.tool?.name ?? 'Request Repeater';
  readonly toolDescription =
    this.tool?.description ?? 'Send a GET, POST or DELETE request for each value substituted into a URL template';

  // Mutable array type: p-selectbutton's `options` input is typed `any[]`, and a ReadonlyArray is
  // not assignable to it under strictTemplates.
  readonly filterOptions: { label: string; value: ResultFilter }[] = [
    { label: 'All', value: 'all' },
    { label: '2xx', value: '2xx' },
    { label: '3xx', value: '3xx' },
    { label: '4xx', value: '4xx' },
    { label: '5xx', value: '5xx' },
    { label: 'Errors', value: 'errors' },
    { label: 'Anomalies', value: 'anomalies' },
  ];

  /**
   * PrimeNG's Table sorts its `value` array in place, so it gets a copy: the service's `rows`
   * array must stay in index order (events are placed by position).
   */
  readonly tableRows = computed(() => [...this.svc.filteredRows()]);

  readonly virtualScrollItemSize = 37;
  readonly useVirtualScroll = computed(() => this.tableRows().length > VIRTUAL_SCROLL_THRESHOLD);

  readonly selectedResult = computed(() => this.svc.selectedRow()?.result ?? null);

  // "Required" style errors are only shown once the user typed something, to avoid a red form on
  // first open. Run stays disabled either way.
  readonly templateError = computed(() =>
    this.svc.template() === '' ? null : (this.svc.errors().template ?? null),
  );
  /**
   * Message under the values: a warning when a placeholder has no values (Run stays disabled), or
   * the error for too many values.
   */
  readonly valuesNotice = computed<{ severity: 'warn' | 'error'; text: string } | null>(() => {
    const err = this.svc.errors().values;
    if (!err) return null;
    return { severity: err === VALUES_REQUIRED ? 'warn' : 'error', text: err };
  });

  /** Warning when values are typed but there is no placeholder to put them in. */
  readonly ignoredValuesWarning = computed(() => {
    const n = this.svc.valueCount();
    if (this.svc.usesValues() || n === 0) return null;
    const where = this.hasBody() ? 'the URL or body' : 'the URL';
    return `No ${PLACEHOLDER} in ${where}: the ${n} ${n === 1 ? 'value is' : 'values are'} ignored and the request is sent once.`;
  });

  /** Whether the selected method sends the body (shows the Body field). */
  readonly hasBody = computed(() => methodHasBody(this.svc.method()));

  // Template helpers
  readonly statusLabel = statusLabel;
  readonly statusSeverity = statusSeverity;
  readonly formatSize = formatSize;
  readonly mediaType = mediaType;
  readonly formatElapsed = formatElapsed;

  readonly trackRow = (_: number, row: RepeaterRow): number => row.index;

  onSelectionChange(row: RepeaterRow | RepeaterRow[] | null | undefined): void {
    const selected = Array.isArray(row) ? (row[0] ?? null) : (row ?? null);
    this.svc.select(selected ? selected.index : null);
  }

  // ---- Import from cURL dialog (transient UI state, not kept across navigation) ----
  readonly curlDialogVisible = signal(false);
  readonly curlText = signal('');
  readonly curlParse = computed<{ ok: CurlImport | null; error: string | null }>(() => {
    const text = this.curlText().trim();
    if (text === '') return { ok: null, error: null };
    try {
      return { ok: parseCurl(text), error: null };
    } catch (e) {
      return { ok: null, error: e instanceof CurlParseError ? e.message : String(e) };
    }
  });

  openCurlImport(): void {
    this.curlText.set('');
    this.curlDialogVisible.set(true);
  }

  confirmCurlImport(): void {
    const parsed = this.curlParse().ok;
    if (!parsed || this.svc.running()) return;
    this.svc.applyCurlImport(parsed);
    this.curlDialogVisible.set(false);
  }

  // Mutable array: p-select's `options` input is typed `any[]`.
  readonly methodOptions: HttpMethod[] = [...HTTP_METHODS];

  /** Explains how values are put into the body, for the Content-Type that will be sent. */
  readonly bodyHint = computed(() => {
    const ct = this.svc.headers().find((h) => h.name.trim().toLowerCase() === 'content-type')?.value.trim();
    const isForm = (ct ?? FORM_CONTENT_TYPE).split(';')[0].trim().toLowerCase() === FORM_CONTENT_TYPE;
    const sent = ct ? `Content-Type: ${ct} (custom header)` : `Content-Type: ${FORM_CONTENT_TYPE} (default; add a header to change it)`;
    const how = isForm
      ? this.svc.options().urlEncode
        ? 'values are URL-encoded'
        : 'values are inserted as-is (URL-encoding is off)'
      : 'values are inserted as-is';
    return `${sent} — ${how}.`;
  });

  // ---- Insert [PLACEHOLDER] at the cursor (URL template or body) ----
  /** Whether each input has had focus, so its selection reflects where the user was. */
  templateTouched = false;
  bodyTouched = false;

  insertPlaceholder(input: HTMLInputElement | HTMLTextAreaElement, field: 'template' | 'body'): void {
    this.insertAtCursor(input, field, PLACEHOLDER);
  }

  /** Inserts the snippet input's text into the URL template at the cursor. */
  insertSnippet(input: HTMLInputElement): void {
    const text = this.svc.snippet();
    if (text !== '') this.insertAtCursor(input, 'template', text);
  }

  private insertAtCursor(input: HTMLInputElement | HTMLTextAreaElement, field: 'template' | 'body', text: string): void {
    const touched = field === 'body' ? this.bodyTouched : this.templateTouched;
    const caret = touched
      ? this.svc.insertText(text, input.selectionStart, input.selectionEnd, field)
      : this.svc.insertText(text, null, null, field);
    // ngModel writes the new value on the next change detection; place the caret after that.
    setTimeout(() => {
      input.focus();
      input.setSelectionRange(caret, caret);
    });
  }

  // ---- Options panel ----
  /** One-line summary shown in the collapsed Options header. */
  readonly optionsSummary = computed(() => {
    const o = this.svc.options();
    const headerCount = this.svc.headers().filter((h) => h.name.trim() !== '').length;
    const parts = [
      `concurrency ${o.concurrency}`,
      `delay ${o.delayMs} ms`,
      `timeout ${o.timeoutSecs} s`,
      o.followRedirects ? 'follow redirects' : 'no redirects',
    ];
    if (o.acceptInvalidCerts || this.svc.proxyEnabled()) parts.push('insecure TLS');
    if (headerCount > 0) parts.push(`${headerCount} ${headerCount === 1 ? 'header' : 'headers'}`);
    return parts.join(' · ');
  });

  readonly optionsHaveErrors = computed(() => {
    const e = this.svc.errors();
    return !!(e.concurrency || e.delayMs || e.timeoutSecs || Object.keys(e.headers).length > 0);
  });

  onFilterChange(value: ResultFilter | null): void {
    if (value) {
      this.svc.filter.set(value);
    }
  }
}
