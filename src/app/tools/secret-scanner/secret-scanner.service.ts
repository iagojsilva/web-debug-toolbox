import { Injectable, computed, inject, signal } from '@angular/core';
import { TauriService, toAppError } from '../../core/tauri.service';
import { ScanResult } from './secret-scanner.models';

/** State for the Secret Scanner tool. Root-provided so it survives navigation. */
@Injectable({ providedIn: 'root' })
export class SecretScannerService {
  private readonly tauri = inject(TauriService);

  /** Folder to scan (may start with `~`). */
  readonly path = signal('');
  readonly scanning = signal(false);
  readonly error = signal<string | null>(null);
  readonly result = signal<ScanResult | null>(null);

  readonly findings = computed(() => this.result()?.findings ?? []);
  readonly highCount = computed(() => this.findings().filter((f) => f.confidence === 'high').length);
  readonly mediumCount = computed(() => this.findings().filter((f) => f.confidence === 'medium').length);

  /** Scans the folder in `path` via the Rust backend. No-op while already scanning or path empty. */
  async scan(): Promise<void> {
    const path = this.path().trim();
    if (!path || this.scanning()) return;
    this.scanning.set(true);
    this.error.set(null);
    try {
      const res = await this.tauri.invoke<ScanResult>('secret_scanner_scan', { path });
      this.result.set(res);
    } catch (e) {
      this.error.set(toAppError(e).message);
      this.result.set(null);
    } finally {
      this.scanning.set(false);
    }
  }
}
