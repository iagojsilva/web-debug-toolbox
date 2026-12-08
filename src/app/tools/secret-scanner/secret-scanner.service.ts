import { Injectable, computed, inject, signal } from '@angular/core';
import { TauriService, toAppError } from '../../core/tauri.service';
import {
  SECRET_SCANNER_STORAGE,
  addRecentPath,
  loadRecentPaths,
  saveRecentPaths,
} from './secret-scanner-persistence';
import { Category, ScanResult } from './secret-scanner.models';

/** State for the Secret Scanner tool. Root-provided so it survives navigation. */
@Injectable({ providedIn: 'root' })
export class SecretScannerService {
  private readonly tauri = inject(TauriService);
  private readonly storage = inject(SECRET_SCANNER_STORAGE);

  /** Folder to scan (may start with `~`). */
  readonly path = signal('');
  readonly scanning = signal(false);
  readonly error = signal<string | null>(null);
  readonly result = signal<ScanResult | null>(null);

  /** Recently scanned folders, most recent first; click one to prefill the input. */
  readonly recentPaths = signal<string[]>(loadRecentPaths(this.storage));

  /** Active category filter for the results table; null shows everything. */
  readonly filter = signal<Category | null>(null);

  readonly findings = computed(() => this.result()?.findings ?? []);
  readonly secretCount = computed(() => this.findings().filter((f) => f.category === 'secret').length);
  readonly certificateCount = computed(() => this.findings().filter((f) => f.category === 'certificate').length);
  readonly deepLinkCount = computed(() => this.findings().filter((f) => f.category === 'deepLink').length);

  /** Findings after applying the active category filter. */
  readonly visibleFindings = computed(() => {
    const f = this.filter();
    return f ? this.findings().filter((x) => x.category === f) : this.findings();
  });

  /** Prefills the input with a recent path (does not scan). */
  usePath(path: string): void {
    this.path.set(path);
  }

  /** Toggles the category filter: clicking the active one clears it. */
  toggleFilter(category: Category): void {
    this.filter.update((current) => (current === category ? null : category));
  }

  /** Scans the folder in `path` via the Rust backend. No-op while already scanning or path empty. */
  async scan(): Promise<void> {
    const path = this.path().trim();
    if (!path || this.scanning()) return;
    this.scanning.set(true);
    this.error.set(null);
    this.filter.set(null);
    try {
      const res = await this.tauri.invoke<ScanResult>('secret_scanner_scan', { path });
      this.result.set(res);
      this.rememberPath(path);
    } catch (e) {
      this.error.set(toAppError(e).message);
      this.result.set(null);
    } finally {
      this.scanning.set(false);
    }
  }

  private rememberPath(path: string): void {
    const next = addRecentPath(this.recentPaths(), path);
    this.recentPaths.set(next);
    saveRecentPaths(this.storage, next);
  }
}
