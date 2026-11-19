import { Injectable, inject, signal } from '@angular/core';
import { TauriService, toAppError } from '../tauri.service';
import { AppSettings, defaultSettings } from './settings.models';

/** App-wide settings (§5). Loaded once at startup by AppComponent. */
@Injectable({ providedIn: 'root' })
export class SettingsService {
  private readonly tauri = inject(TauriService);

  /** Last saved / loaded settings. */
  readonly settings = signal<AppSettings>(defaultSettings());
  readonly loaded = signal(false);

  async load(): Promise<void> {
    try {
      const s = await this.tauri.invoke<AppSettings>('settings_get');
      this.settings.set(s);
    } catch (e) {
      console.warn('Failed to load settings, using defaults:', toAppError(e).message);
    } finally {
      this.loaded.set(true);
    }
  }

  /** Saves through the backend (which validates). Rejects with an AppError on failure. */
  async save(settings: AppSettings): Promise<AppSettings> {
    const saved = await this.tauri.invoke<AppSettings>('settings_set', { settings });
    this.settings.set(saved);
    return saved;
  }
}
