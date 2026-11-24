import { Component, computed, inject, signal } from '@angular/core';
import { Router } from '@angular/router';
import { MenuItem, ScrollerOptions } from 'primeng/api';
import { FormsModule } from '@angular/forms';
import { ButtonModule } from 'primeng/button';
import { CheckboxModule } from 'primeng/checkbox';
import { ChipModule } from 'primeng/chip';
import { ContextMenuModule } from 'primeng/contextmenu';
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
import { RequestRepeaterService } from '../request-repeater/request-repeater.service';
import { entryStatusLabel, headerValue } from './proxy-history';
import { hostMatches, subdomainPattern } from './proxy-scope';
import { toRepeaterImport } from './send-to-repeater';
import { fromCapturedRequest } from '../swapper/from-proxy';
import { Slot } from '../swapper/swapper.models';
import { SwapperService } from '../swapper/swapper.service';
import { PROXY_MAGIC_HOST, ProxyEntry } from './proxy.models';
import { ProxyService } from './proxy.service';
import { ProxyDetailComponent } from './proxy-detail/proxy-detail.component';

@Component({
  selector: 'app-proxy',
  imports: [
    FormsModule,
    ButtonModule,
    CheckboxModule,
    ChipModule,
    ContextMenuModule,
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
  private readonly repeater = inject(RequestRepeaterService);
  private readonly router = inject(Router);
  private readonly swapper = inject(SwapperService);
  /** Shown after "Send to Swapper", with a button to open it. */
  readonly swapperNotice = signal<string | null>(null);

  private readonly tool = TOOLS.find((t) => t.id === 'proxy');
  readonly toolName = this.tool?.name ?? 'Proxy';
  readonly toolDescription = this.tool?.description ?? '';
  readonly caUrl = `http://${PROXY_MAGIC_HOST}/ca.crt`;

  readonly virtualScrollItemSize = 37;
  /**
   * PrimeNG's table turns `autoSize` on, which re-measures the scroller whenever the row count
   * changes and in doing so snaps it back to the top: every new request lost the scroll position.
   */
  readonly virtualScrollOptions: ScrollerOptions = { autoSize: false };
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

  /** Items of the right-click menu, built for the row that was clicked. */
  readonly menuItems = signal<MenuItem[]>([]);
  /** The "add a host to scope" input. */
  readonly scopeInput = signal('');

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

  onContextMenu(entry: ProxyEntry | null | undefined): void {
    this.menuItems.set(entry ? this.contextItems(entry) : []);
  }

  /** Send to the repeater, add the host / its domain and subdomains to the scope, remove patterns matching it, copy the URL. */
  contextItems(entry: ProxyEntry): MenuItem[] {
    const host = entry.hostname;
    const scope = this.svc.scope();
    const items: MenuItem[] = [
      {
        label: 'Send to Repeater',
        icon: 'pi pi-replay',
        command: () => this.sendToRepeater(entry),
      },
      ...(['A', 'B'] as const).map((slot) => ({
        label: `Send to Swapper as ${slot}${this.swapper.slots()[slot] ? ' (replace)' : ''}`,
        icon: 'pi pi-sync',
        command: () => this.sendToSwapper(entry, slot),
      })),
      { separator: true },
    ];
    if (host) {
      items.push({
        label: `Add ${host} to scope`,
        icon: 'pi pi-plus-circle',
        disabled: scope.includes(host),
        command: () => this.svc.addToScope(host),
      });
      const sub = subdomainPattern(host);
      if (sub) {
        // The domain itself as well: `*.example.com` alone does not match `example.com`.
        const domain = sub.slice(2);
        items.push({
          label: `Add ${domain} and subdomains to scope`,
          icon: 'pi pi-sitemap',
          disabled: scope.includes(domain) && scope.includes(sub),
          command: () => this.svc.addToScope(domain) && this.svc.addToScope(sub),
        });
      }
      for (const p of scope.filter((p) => hostMatches(p, host))) {
        items.push({
          label: `Remove ${p} from scope`,
          icon: 'pi pi-minus-circle',
          command: () => this.svc.removeFromScope(p),
        });
      }
      items.push({ separator: true });
    }
    items.push({ label: 'Copy URL', icon: 'pi pi-copy', command: () => this.copy(entry.request.url) });
    return items;
  }

  /** Loads the request into the Request Repeater's form and opens it. */
  sendToRepeater(entry: ProxyEntry): void {
    if (this.repeater.running()) {
      this.svc.error.set('The Request Repeater is running; wait for it to finish or cancel it first');
      return;
    }
    this.repeater.importFrom(toRepeaterImport(entry.request), 'the Proxy');
    void this.router.navigate(['/tools/request-repeater']);
  }

  /** Puts the request into a Swapper slot; stays on the Proxy so the other slot can be filled. */
  sendToSwapper(entry: ProxyEntry, slot: Slot): void {
    this.swapper.setSlot(slot, fromCapturedRequest(entry.request));
    const other: Slot = slot === 'A' ? 'B' : 'A';
    const next = this.swapper.slots()[other]
      ? 'Both slots are filled.'
      : `Now right-click another request → Send to Swapper as ${other}.`;
    this.swapperNotice.set(`Sent ${entry.request.method} ${entry.path} to the Swapper as ${slot}. ${next}`);
  }

  openSwapper(): void {
    this.swapperNotice.set(null);
    void this.router.navigate(['/tools/swapper']);
  }

  addScopeInput(): void {
    if (this.scopeInput().trim() === '') return;
    if (this.svc.addToScope(this.scopeInput())) this.scopeInput.set('');
  }

  private async copy(text: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(text);
    } catch (e) {
      console.warn('Clipboard write failed', e);
    }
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
