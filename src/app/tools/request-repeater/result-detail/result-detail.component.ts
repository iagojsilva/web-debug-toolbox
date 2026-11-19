import { Component, computed, inject, input, linkedSignal, signal } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { DomSanitizer, SafeHtml } from '@angular/platform-browser';
import { ButtonModule } from 'primeng/button';
import { MessageModule } from 'primeng/message';
import { SelectButtonModule } from 'primeng/selectbutton';
import { TabsModule } from 'primeng/tabs';
import { RepeaterResult } from '../request-repeater.models';
import { BodyView, availableViews, buildSrcdoc, defaultView, prettyJson } from './body-view';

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

  readonly result = input<RepeaterResult | null>(null);

  readonly views = computed(() => availableViews(this.result()));
  readonly viewOptions = computed(() =>
    this.views().map((v) => ({ label: VIEW_LABELS[v], value: v })),
  );
  /** Selected body view; resets to the default view whenever the result changes. */
  readonly view = linkedSignal<BodyView>(() => defaultView(this.result()));

  readonly prettyJson = computed(() => prettyJson(this.result()?.body));

  readonly srcdoc = computed<SafeHtml>(() =>
    // The iframe is sandboxed (no scripts, forms or same-origin) and the CSP meta blocks all network loads.
    this.sanitizer.bypassSecurityTrustHtml(buildSrcdoc(this.result()?.body ?? '')),
  );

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
