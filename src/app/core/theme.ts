import { DOCUMENT, DestroyRef, Injectable, computed, effect, inject, signal } from '@angular/core';
import { browserStorage } from './browser-storage';

export type ThemeMode = 'light' | 'dark' | 'system';

export const THEME_MODES: readonly ThemeMode[] = ['light', 'dark', 'system'];

/** localStorage key for the chosen theme. */
export const THEME_KEY = 'wdt.theme';

/** Class on <html> that turns on PrimeNG's dark tokens (`darkModeSelector` in app.config.ts). */
export const DARK_CLASS = 'app-dark';

/** Saved theme; light when nothing (or something unknown) is saved. */
export function loadThemeMode(storage: Storage | null): ThemeMode {
  try {
    const v = storage?.getItem(THEME_KEY);
    return THEME_MODES.includes(v as ThemeMode) ? (v as ThemeMode) : 'light';
  } catch {
    return 'light';
  }
}

export function saveThemeMode(storage: Storage | null, mode: ThemeMode): void {
  try {
    storage?.setItem(THEME_KEY, mode);
  } catch {
    // Storage full or blocked: the choice simply isn't remembered.
  }
}

export function resolveDark(mode: ThemeMode, systemPrefersDark: boolean): boolean {
  return mode === 'dark' || (mode === 'system' && systemPrefersDark);
}

/** Puts the dark class and `color-scheme` (native scrollbars, form controls) on the root element. */
export function applyTheme(root: HTMLElement, dark: boolean): void {
  root.classList.toggle(DARK_CLASS, dark);
  root.style.colorScheme = dark ? 'dark' : 'light';
}

/**
 * App theme: light by default, or dark, or following the OS. The choice is kept in the webview's
 * localStorage and read synchronously, so the first frame already has the right colors.
 */
@Injectable({ providedIn: 'root' })
export class ThemeService {
  private readonly root = inject(DOCUMENT).documentElement;
  private readonly storage = browserStorage();
  private readonly media = globalThis.matchMedia?.('(prefers-color-scheme: dark)') ?? null;
  private readonly systemDark = signal(this.media?.matches ?? false);

  readonly mode = signal<ThemeMode>(loadThemeMode(this.storage));
  readonly dark = computed(() => resolveDark(this.mode(), this.systemDark()));

  constructor() {
    applyTheme(this.root, this.dark());
    effect(() => applyTheme(this.root, this.dark()));
    effect(() => saveThemeMode(this.storage, this.mode()));

    const onChange = (e: MediaQueryListEvent) => this.systemDark.set(e.matches);
    this.media?.addEventListener('change', onChange);
    inject(DestroyRef).onDestroy(() => this.media?.removeEventListener('change', onChange));
  }

  /** Quick toggle: switches to the opposite of what is shown now (leaving "system"). */
  toggle(): void {
    this.mode.set(this.dark() ? 'light' : 'dark');
  }
}
