import { Component, computed, effect, inject, input, linkedSignal, signal, untracked } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { DomSanitizer, SafeHtml } from '@angular/platform-browser';
import { ButtonModule } from 'primeng/button';
import { MessageModule } from 'primeng/message';
import { SelectButtonModule } from 'primeng/selectbutton';
import { TabsModule } from 'primeng/tabs';
import { FetchedStylesheet, RepeaterResult } from '../request-repeater.models';
import { RequestRepeaterService } from '../request-repeater.service';
import { BodyView, availableViews, buildSrcdoc, defaultView, prettyJson } from './body-view';
import { buildStyledSrcdoc, findStylesheetLinks, forwardedHeaders } from './preview-styles';
import { PreviewStylesService } from './preview-styles.service';

interface PreviewStyles {
  result: RepeaterResult;
  urls: string[];
  /** null while loading. */
  sheets: FetchedStylesheet[] | null;
}

const VIEW_LABELS: Record<BodyView, string> = {
  json: 'Pretty JSON',
  html: 'HTML preview',
  raw: 'Raw',
};

@Component({
  selector: 'app-result-detail',
  imports: [FormsModule, ButtonModule, MessageModule, SelectButtonModule, TabsModule],
  templateUrl: './result-detail.component.html',
  styleUrl: './result-detail.component.scss',
})
export class ResultDetailComponent {
  private readonly sanitizer = inject(DomSanitizer);
  private readonly previewStyles = inject(PreviewStylesService);
  private readonly repeater = inject(RequestRepeaterService);

  readonly result = input<RepeaterResult | null>(null);

  readonly views = computed(() => availableViews(this.result()));
  readonly viewOptions = computed(() =>
    this.views().map((v) => ({ label: VIEW_LABELS[v], value: v })),
  );
  /** Selected body view; resets to the default view whenever the result changes. */
  readonly view = linkedSignal<BodyView>(() => defaultView(this.result()));

  readonly prettyJson = computed(() => prettyJson(this.result()?.body));

  /** Stylesheets of the current result's page, loaded by the backend for the HTML preview. */
  private readonly styles = signal<PreviewStyles | null>(null);

  constructor() {
    // Load the page's stylesheets when its HTML preview is shown (once per result).
    effect(() => {
      const r = this.result();
      if (this.view() !== 'html' || !r || r.body === null || r.isBinary) return;
      if (untracked(this.styles)?.result === r) return;

      const urls = findStylesheetLinks(r.body, r.finalUrl ?? r.url);
      this.styles.set({ result: r, urls, sheets: urls.length === 0 ? [] : null });
      if (urls.length === 0) return;

      const insecure = untracked(
        () => this.repeater.options().acceptInvalidCerts || this.repeater.proxyEnabled(),
      );
      void this.previewStyles.load(urls, forwardedHeaders(r.requestHeaders), insecure).then((sheets) => {
        if (this.styles()?.result === r) this.styles.set({ result: r, urls, sheets });
      });
    });
  }

  /** "Loading 3 stylesheets…" / "3 stylesheets applied" / "2 of 3 stylesheets applied", or null. */
  readonly stylesStatus = computed<{ text: string; failures: string[]; loading: boolean } | null>(() => {
    const s = this.styles();
    if (!s || s.result !== this.result() || s.urls.length === 0) return null;
    const n = s.urls.length;
    const plural = n === 1 ? 'stylesheet' : 'stylesheets';
    if (s.sheets === null) return { text: `Loading ${n} ${plural}…`, failures: [], loading: true };
    const failed = s.sheets.filter((x) => x.css === null);
    const ok = n - failed.length;
    return {
      text: failed.length === 0 ? `${n} ${plural} applied` : `${ok} of ${n} ${plural} applied`,
      failures: failed.map((x) => `${x.url}: ${x.error ?? 'failed'}`),
      loading: false,
    };
  });

  readonly srcdoc = computed<SafeHtml>(() => {
    // The iframe is sandboxed (no scripts, forms or same-origin) and the CSP meta blocks all network
    // loads, so external stylesheets are fetched by the backend and inlined.
    const r = this.result();
    const body = r?.body ?? '';
    const s = this.styles();
    const loaded = s && r && s.result === r && s.sheets ? s.sheets.filter((x) => x.css !== null) : [];
    const html =
      r && loaded.length > 0
        ? buildStyledSrcdoc(body, r.finalUrl ?? r.url, new Map(loaded.map((x) => [x.url, x.css!])))
        : buildSrcdoc(body);
    return this.sanitizer.bypassSecurityTrustHtml(html);
  });

  readonly showFinalUrl = computed(() => {
    const r = this.result();
    return !!r && r.finalUrl !== null && r.finalUrl !== r.url;
  });

  readonly copied = signal(false);
  private copiedTimer: ReturnType<typeof setTimeout> | undefined;

  setView(view: BodyView | null): void {
    if (view) {
      this.view.set(view);
    }
  }

  /** Text copied by the Copy button: the current view's text (raw HTML for the HTML preview). */
  copyText(): string {
    const r = this.result();
    if (!r || r.body === null) {
      return '';
    }
    if (this.view() === 'json') {
      return this.prettyJson() ?? r.body;
    }
    return r.body;
  }

  async copy(): Promise<void> {
    try {
      await navigator.clipboard.writeText(this.copyText());
      this.copied.set(true);
      clearTimeout(this.copiedTimer);
      this.copiedTimer = setTimeout(() => this.copied.set(false), 1500);
    } catch (e) {
      console.warn('Clipboard write failed', e);
    }
  }
}
