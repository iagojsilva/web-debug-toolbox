import { Injectable, computed, effect, inject, signal } from '@angular/core';
import { SettingsService } from '../../core/settings/settings.service';
import { TauriService, toAppError } from '../../core/tauri.service';
import { PROXY_STORAGE, loadProxyConfig, saveProxyConfig, validPort } from './proxy-config';
import { History, applyEvent, emptyHistory, failPending, indexOfKey, matchesFilter } from './proxy-history';
import { MAX_SCOPE_PATTERNS, inScope, normalizeScopePattern } from './proxy-scope';
import { ProxyConfig, ProxyEntry, ProxyEvent, ProxyStatus } from './proxy.models';

const STOPPED: ProxyStatus = { running: false, port: null, caCertPath: null };

/**
 * State of the Proxy tool. Root-provided so the history and a running proxy survive navigating
 * away from the tool (§4.2).
 */
@Injectable({ providedIn: 'root' })
export class ProxyService {
  private readonly tauri = inject(TauriService);
  private readonly settingsService = inject(SettingsService);
  private readonly storage = inject(PROXY_STORAGE);

  readonly config = signal<ProxyConfig>(loadProxyConfig(this.storage));
  readonly status = signal<ProxyStatus>(STOPPED);
  /** A start/stop call is in flight. */
  readonly busy = signal(false);
  readonly error = signal<string | null>(null);
  /** Result of the last "Open browser" (name of the browser started). */
  readonly browserNotice = signal<string | null>(null);

  readonly history = signal<History>(emptyHistory());
  readonly filter = signal('');
  readonly selectedKey = signal<number | null>(null);
  /** History order: most recent request at the top (default) or at the bottom. */
  readonly newestFirst = signal(true);

  readonly running = computed(() => this.status().running);
  readonly portError = computed(() =>
    validPort(this.config().port) ? null : 'Port must be a whole number from 1 to 65535',
  );
  readonly entries = computed(() => this.history().entries);
  /** Host patterns whose requests are recorded (and shown); empty = everything. */
  readonly scope = computed(() => this.config().scope);
  readonly visibleEntries = computed<ProxyEntry[]>(() => {
    const f = this.filter();
    const scope = this.scope();
    const all = this.entries();
    const shown = f.trim() === '' && scope.length === 0 ? all : all.filter((e) => inScope(scope, e.hostname) && matchesFilter(e, f));
    return this.newestFirst() ? shown.slice().reverse() : shown;
  });
  /** Entries hidden only because they are out of scope (recorded before the scope changed). */
  readonly outOfScopeCount = computed(() => {
    const scope = this.scope();
    return scope.length === 0 ? 0 : this.entries().filter((e) => !inScope(scope, e.hostname)).length;
  });
  readonly selected = computed<ProxyEntry | null>(() => {
    const key = this.selectedKey();
    if (key === null) return null;
    const entries = this.entries();
    const i = indexOfKey(entries, key);
    return i < 0 ? null : entries[i];
  });
  /** App-wide proxy from Settings: the proxy forwards through it. */
  readonly upstreamProxy = computed(() => {
    const p = this.settingsService.settings().proxy;
    return p.enabled ? p.url : null;
  });

  private readonly ready: Promise<void>;

  constructor() {
    effect(() => saveProxyConfig(this.storage, this.config()));
    this.ready = this.reattach();
  }

  /** After a webview reload the backend may still be running: show it and receive its events. */
  private async reattach(): Promise<void> {
    try {
      const status = await this.tauri.invoke<ProxyStatus>('proxy_status');
      if (status.running) {
        this.status.set(await this.tauri.invoke<ProxyStatus>('proxy_attach', { onEvent: this.channel() }));
      } else {
        this.status.set(status);
      }
    } catch (e) {
      console.warn('Could not read the proxy status', e);
    }
  }

  /** Incremented on every start/attach/stop: events from an older channel are ignored. */
  private run = 0;

  private channel() {
    const run = ++this.run;
    return this.tauri.createChannel<ProxyEvent>((e) => {
      if (run === this.run) this.onEvent(e);
    });
  }

  onEvent(event: ProxyEvent): void {
    this.history.update((h) => applyEvent(h, event));
  }

  setPort(port: number | null): void {
    this.config.update((c) => ({ ...c, port: port ?? NaN }));
  }

  setAcceptInvalidCerts(value: boolean): void {
    this.config.update((c) => ({ ...c, acceptInvalidCerts: value }));
  }

  /** Adds a host or `*` pattern to the scope. Returns false (with an error shown) when invalid. */
  addToScope(raw: string): boolean {
    const p = normalizeScopePattern(raw);
    if (p === null) {
      this.error.set(`"${raw.trim()}" is not a host name or pattern like *.example.com`);
      return false;
    }
    const scope = this.scope();
    if (scope.includes(p)) return true;
    if (scope.length >= MAX_SCOPE_PATTERNS) {
      this.error.set(`At most ${MAX_SCOPE_PATTERNS} scope hosts`);
      return false;
    }
    this.setScope([...scope, p]);
    return true;
  }

  removeFromScope(pattern: string): void {
    this.setScope(this.scope().filter((p) => p !== pattern));
  }

  clearScope(): void {
    this.setScope([]);
  }

  private setScope(scope: string[]): void {
    this.config.update((c) => ({ ...c, scope }));
    // Applies to the running proxy at once (and is sent with the config on the next start).
    this.tauri.invoke<string[]>('proxy_set_scope', { scope }).catch((e) => this.error.set(toAppError(e).message));
  }

  async start(): Promise<void> {
    await this.ready;
    if (this.running() || this.busy() || this.portError()) return;
    this.busy.set(true);
    this.error.set(null);
    // Backend ids restart at 1: forget the old id -> entry mapping, keep the entries.
    this.history.update((h) => ({ ...h, byId: new Map() }));
    try {
      this.status.set(
        await this.tauri.invoke<ProxyStatus>('proxy_start', { config: this.config(), onEvent: this.channel() }),
      );
    } catch (e) {
      this.error.set(toAppError(e).message);
    } finally {
      this.busy.set(false);
    }
  }

  async stop(): Promise<void> {
    if (!this.running() || this.busy()) return;
    this.busy.set(true);
    try {
      this.status.set(await this.tauri.invoke<ProxyStatus>('proxy_stop'));
      this.run++;
      this.history.update((h) => failPending(h));
      this.browserNotice.set(null);
    } catch (e) {
      this.error.set(toAppError(e).message);
    } finally {
      this.busy.set(false);
    }
  }

  async openBrowser(): Promise<void> {
    this.error.set(null);
    try {
      const name = await this.tauri.invoke<string>('proxy_open_browser');
      this.browserNotice.set(`Started ${name} with its own profile, going through the proxy.`);
    } catch (e) {
      this.error.set(toAppError(e).message);
    }
  }

  clear(): void {
    this.history.update((h) => emptyHistory(h.nextKey));
    this.selectedKey.set(null);
  }

  dismissError(): void {
    this.error.set(null);
  }
}
