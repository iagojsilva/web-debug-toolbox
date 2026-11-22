import { Component, computed, inject, input, linkedSignal, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { DomSanitizer, SafeHtml } from '@angular/platform-browser';
import { ButtonModule } from 'primeng/button';
import { MessageModule } from 'primeng/message';
import { SelectButtonModule } from 'primeng/selectbutton';
import { BodyView, availableViews, buildSrcdoc, prettyJson } from '../../request-repeater/result-detail/body-view';
import { formatSize } from '../../request-repeater/format';
import { CapturedBody } from '../proxy.models';

const VIEW_LABELS: Record<BodyView, string> = { json: 'Pretty JSON', html: 'HTML preview', raw: 'Raw' };

/** A captured body: Pretty JSON / sandboxed HTML preview / raw text, with notes for binary or cut bodies. */
@Component({
  selector: 'app-proxy-body',
  imports: [FormsModule, ButtonModule, MessageModule, SelectButtonModule],
  template: `
    @let b = body();
    @if (b.decodeError) {
      <p-message severity="secondary">{{ b.decodeError }} ({{ size() }})</p-message>
    } @else if (b.isBinary) {
      <p-message severity="secondary">Binary content ({{ size() }}) — not displayed</p-message>
    } @else if (b.text === null) {
      <p class="muted">No body</p>
    } @else {
      <div class="body-toolbar">
        <p-selectbutton
          [options]="viewOptions()"
          optionLabel="label"
          optionValue="value"
          [allowEmpty]="false"
          size="small"
          [ngModel]="view()"
          (ngModelChange)="view.set($event)"
        />
        <span class="muted body-meta">
          {{ size() }}@if (b.decodedFrom) {, {{ b.decodedFrom }}-decoded}@if (b.truncated) {, cut to 1 MiB}
        </span>
        <p-button
          [label]="copied() ? 'Copied' : 'Copy'"
          [icon]="copied() ? 'pi pi-check' : 'pi pi-copy'"
          severity="secondary"
          [outlined]="true"
          size="small"
          (onClick)="copy()"
        />
      </div>
      @switch (view()) {
        @case ('json') {
          <pre class="mono body-pre">{{ pretty() }}</pre>
        }
        @case ('html') {
          <iframe class="html-preview" sandbox="" title="HTML preview" [srcdoc]="srcdoc()"></iframe>
        }
        @default {
          <pre class="mono body-pre wrap">{{ b.text }}</pre>
        }
      }
    }
  `,
  styles: `
    :host { display: flex; flex-direction: column; gap: 0.5rem; min-height: 0; }
    .body-toolbar { display: flex; align-items: center; gap: 0.75rem; flex-wrap: wrap; }
    .body-meta { flex: 1 1 auto; font-size: 0.85rem; }
    .body-pre {
      margin: 0; padding: 0.75rem; border-radius: 6px; overflow: auto; max-height: 60vh;
      background: var(--p-content-hover-background); font-size: 0.85rem;
    }
    .wrap { white-space: pre-wrap; word-break: break-all; }
    .html-preview { width: 100%; height: 50vh; border: 1px solid var(--p-content-border-color); border-radius: 6px; background: #fff; }
    .muted { color: var(--p-text-muted-color); }
  `,
})
export class ProxyBodyComponent {
  private readonly sanitizer = inject(DomSanitizer);

  readonly body = input.required<CapturedBody>();
  readonly contentType = input<string | null>(null);

  private readonly asResult = computed(() => ({ body: this.body().text, contentType: this.contentType() }));
  readonly viewOptions = computed(() =>
    availableViews(this.asResult()).map((v) => ({ label: VIEW_LABELS[v], value: v })),
  );
  readonly view = linkedSignal<BodyView>(() => availableViews(this.asResult())[0]);
  readonly pretty = computed(() => prettyJson(this.body().text));
  readonly srcdoc = computed<SafeHtml>(() =>
    // Sandboxed, scripts off, and the CSP meta blocks every network load.
    this.sanitizer.bypassSecurityTrustHtml(buildSrcdoc(this.body().text ?? '')),
  );
  readonly size = computed(() => formatSize(this.body().sizeBytes));

  readonly copied = signal(false);
  private timer: ReturnType<typeof setTimeout> | undefined;

  async copy(): Promise<void> {
    const text = this.view() === 'json' ? (this.pretty() ?? this.body().text) : this.body().text;
    try {
      await navigator.clipboard.writeText(text ?? '');
      this.copied.set(true);
      clearTimeout(this.timer);
      this.timer = setTimeout(() => this.copied.set(false), 1500);
    } catch (e) {
      console.warn('Clipboard write failed', e);
    }
  }
}
