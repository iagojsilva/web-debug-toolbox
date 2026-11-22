import { Component, computed, input } from '@angular/core';
import { MessageModule } from 'primeng/message';
import { TabsModule } from 'primeng/tabs';
import { TagModule } from 'primeng/tag';
import { ProxyBodyComponent } from '../proxy/proxy-detail/proxy-body.component';
import { TagSeverity, formatSize } from '../request-repeater/format';
import { headerValue } from './swap-parts';
import { SwapperResult } from './swapper.models';

/** One response of a fire: status, time, size, headers and body. */
@Component({
  selector: 'app-swapper-result',
  imports: [MessageModule, TabsModule, TagModule, ProxyBodyComponent],
  template: `
    @let r = result();
    <div class="result-head">
      <span class="result-title">{{ title() }}</span>
      @if (r.response; as resp) {
        <p-tag [value]="'' + resp.status" [severity]="severity()" />
        <span class="muted">{{ resp.durationMs }} ms · {{ size() }}</span>
      } @else {
        <p-tag value="ERR" severity="danger" />
      }
    </div>
    @if (r.error) {
      <p-message severity="error" styleClass="result-error">{{ r.error }}</p-message>
    }
    @if (r.response; as resp) {
      <p-tabs value="body">
        <p-tablist>
          <p-tab value="body">Body</p-tab>
          <p-tab value="headers">Headers</p-tab>
        </p-tablist>
        <p-tabpanels>
          <p-tabpanel value="body">
            <app-proxy-body [body]="resp.body" [contentType]="contentType()" />
          </p-tabpanel>
          <p-tabpanel value="headers">
            @if (r.finalUrl) {
              <div class="mono final-url">{{ r.finalUrl }}</div>
            }
            <table class="kv-table">
              <tbody>
                @for (h of resp.headers; track $index) {
                  <tr>
                    <th class="mono">{{ h.name }}</th>
                    <td class="mono">{{ h.value }}</td>
                  </tr>
                }
              </tbody>
            </table>
          </p-tabpanel>
        </p-tabpanels>
      </p-tabs>
    }
  `,
  styles: `
    :host { display: flex; flex-direction: column; gap: 0.5rem; min-width: 0; }
    .result-head { display: flex; align-items: center; gap: 0.6rem; flex-wrap: wrap; }
    .result-title { font-weight: 600; }
    .muted { color: var(--p-text-muted-color); font-size: 0.85rem; }
    .final-url { font-size: 0.85rem; margin-bottom: 0.5rem; word-break: break-all; }
    .kv-table { width: 100%; border-collapse: collapse; font-size: 0.85rem; }
    .kv-table th, .kv-table td {
      text-align: left; vertical-align: top; padding: 0.25rem 0.5rem;
      border-bottom: 1px solid var(--p-content-border-color); word-break: break-all;
    }
    .kv-table th { width: 30%; font-weight: 500; color: var(--p-text-muted-color); }
  `,
})
export class SwapperResultComponent {
  readonly result = input.required<SwapperResult>();
  readonly title = input('');

  readonly contentType = computed(() => headerValue(this.result().response?.headers ?? [], 'content-type'));
  readonly size = computed(() => formatSize(this.result().response?.body.sizeBytes));
  readonly severity = computed<TagSeverity>(() => {
    const s = this.result().response?.status ?? 0;
    if (s >= 500) return 'danger';
    if (s >= 400) return 'warn';
    if (s >= 300) return 'info';
    if (s >= 200) return 'success';
    return 'secondary';
  });
}
