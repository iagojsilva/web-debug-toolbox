import { Component, computed, inject } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { ButtonModule } from 'primeng/button';
import { CheckboxModule } from 'primeng/checkbox';
import { IconFieldModule } from 'primeng/iconfield';
import { InputIconModule } from 'primeng/inputicon';
import { InputNumberModule } from 'primeng/inputnumber';
import { InputTextModule } from 'primeng/inputtext';
import { MessageModule } from 'primeng/message';
import { SplitterModule } from 'primeng/splitter';
import { TableModule } from 'primeng/table';
import { TagModule } from 'primeng/tag';
import { TooltipModule } from 'primeng/tooltip';
import { TOOLS } from '../../core/tool-registry';
import { TagSeverity, formatSize, mediaType } from '../request-repeater/format';
import { entryStatusLabel, headerValue } from './proxy-history';
import { PROXY_MAGIC_HOST, ProxyEntry } from './proxy.models';
import { ProxyService } from './proxy.service';
import { ProxyDetailComponent } from './proxy-detail/proxy-detail.component';

const VIRTUAL_SCROLL_THRESHOLD = 200;

@Component({
  selector: 'app-proxy',
  imports: [
    FormsModule,
    ButtonModule,
    CheckboxModule,
    IconFieldModule,
    InputIconModule,
    InputNumberModule,
    InputTextModule,
    MessageModule,
    SplitterModule,
    TableModule,
    TagModule,
    TooltipModule,
    ProxyDetailComponent,
  ],
  templateUrl: './proxy.component.html',
  styleUrl: './proxy.component.scss',
})
export class ProxyComponent {
  readonly svc = inject(ProxyService);

  private readonly tool = TOOLS.find((t) => t.id === 'proxy');
  readonly toolName = this.tool?.name ?? 'Proxy';
  readonly toolDescription = this.tool?.description ?? '';
  readonly caUrl = `http://${PROXY_MAGIC_HOST}/ca.crt`;

  readonly virtualScrollItemSize = 37;
  readonly useVirtualScroll = computed(() => this.svc.visibleEntries().length > VIRTUAL_SCROLL_THRESHOLD);
  readonly countLabel = computed(() => {
    const shown = this.svc.visibleEntries().length;
    const total = this.svc.entries().length;
    const noun = total === 1 ? 'request' : 'requests';
    return shown === total ? `${total} ${noun}` : `${shown} of ${total} ${noun}`;
  });
  readonly listenAddress = computed(() => {
    const port = this.svc.status().port;
    return port === null ? null : `127.0.0.1:${port}`;
  });

  readonly trackEntry = (_: number, e: ProxyEntry): number => e.key;
  readonly statusLabel = entryStatusLabel;
  readonly formatSize = formatSize;

  statusSeverity(e: ProxyEntry): TagSeverity {
    const s = e.response?.status;
    if (s === undefined) return e.state === 'failed' ? 'danger' : 'secondary';
    if (s >= 500) return 'danger';
    if (s >= 400) return 'warn';
    if (s >= 300) return 'info';
    if (s >= 200) return 'success';
    return 'secondary';
  }

  type(e: ProxyEntry): string {
    return mediaType(headerValue(e.response?.headers, 'content-type'));
  }

  onSelectionChange(entry: ProxyEntry | ProxyEntry[] | null | undefined): void {
    const e = Array.isArray(entry) ? entry[0] : entry;
    this.svc.selectedKey.set(e?.key ?? null);
  }

  async copyCaPath(): Promise<void> {
    const path = this.svc.status().caCertPath;
    if (!path) return;
    try {
      await navigator.clipboard.writeText(path);
    } catch (e) {
      console.warn('Clipboard write failed', e);
    }
  }
}
