import { Component, computed, effect, inject, signal, untracked } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { MessageService } from 'primeng/api';
import { ButtonModule } from 'primeng/button';
import { InputTextModule } from 'primeng/inputtext';
import { PanelModule } from 'primeng/panel';
import { SelectButtonModule } from 'primeng/selectbutton';
import { ToastModule } from 'primeng/toast';
import { ToggleSwitchModule } from 'primeng/toggleswitch';
import { toAppError } from '../tauri.service';
import { ThemeMode, ThemeService } from '../theme';
import { AppSettings, DEFAULT_PROXY_URL, validateProxy } from './settings.models';
import { SettingsService } from './settings.service';

@Component({
  selector: 'app-settings-page',
  imports: [
    FormsModule,
    ButtonModule,
    InputTextModule,
    PanelModule,
    SelectButtonModule,
    ToastModule,
    ToggleSwitchModule,
  ],
  providers: [MessageService],
  templateUrl: './settings-page.component.html',
  styleUrl: './settings-page.component.scss',
})
export class SettingsPageComponent {
  private readonly settingsService = inject(SettingsService);
  private readonly messages = inject(MessageService);

  readonly defaultProxyUrl = DEFAULT_PROXY_URL;

  readonly theme = inject(ThemeService);
  // Mutable array: p-selectbutton's `options` input is typed `any[]`.
  readonly themeOptions: { label: string; value: ThemeMode }[] = [
    { label: 'Light', value: 'light' },
    { label: 'Dark', value: 'dark' },
    { label: 'System', value: 'system' },
  ];

  /** Draft (unsaved) values bound to the form. */
  readonly enabled = signal(false);
  readonly url = signal('');
  readonly saving = signal(false);

  readonly draft = computed<AppSettings>(() => ({
    proxy: { enabled: this.enabled(), url: this.url().trim() },
  }));

  readonly urlError = computed(() => validateProxy(this.draft().proxy));

  readonly dirty = computed(() => {
    const saved = this.settingsService.settings().proxy;
    return saved.enabled !== this.enabled() || saved.url !== this.url();
  });

  readonly canSave = computed(() => !this.saving() && this.urlError() === null);

  constructor() {
    // Whenever the saved settings change (initial load, successful save), refresh the draft.
    effect(() => {
      const saved = this.settingsService.settings();
      untracked(() => {
        this.enabled.set(saved.proxy.enabled);
        this.url.set(saved.proxy.url);
      });
    });
  }

  async save(): Promise<void> {
    if (!this.canSave()) {
      return;
    }
    this.saving.set(true);
    try {
      await this.settingsService.save(this.draft());
      // The effect above resets the draft from the saved value; do it eagerly too.
      this.reset();
      this.messages.add({ severity: 'success', summary: 'Settings saved', life: 3000 });
    } catch (e) {
      this.messages.add({
        severity: 'error',
        summary: 'Could not save settings',
        detail: toAppError(e).message,
        life: 6000,
      });
    } finally {
      this.saving.set(false);
    }
  }

  /** Reverts the form to the last saved value. */
  reset(): void {
    const saved = this.settingsService.settings();
    this.enabled.set(saved.proxy.enabled);
    this.url.set(saved.proxy.url);
  }
}
