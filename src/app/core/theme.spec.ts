import { TestBed } from '@angular/core/testing';
import {
  DARK_CLASS,
  THEME_KEY,
  ThemeService,
  applyTheme,
  loadThemeMode,
  resolveDark,
  saveThemeMode,
} from './theme';

function memoryStorage(initial: Record<string, string> = {}): Storage {
  const map = new Map(Object.entries(initial));
  return {
    get length() {
      return map.size;
    },
    clear: () => map.clear(),
    getItem: (k) => map.get(k) ?? null,
    key: (i) => [...map.keys()][i] ?? null,
    removeItem: (k) => void map.delete(k),
    setItem: (k, v) => void map.set(k, v),
  };
}

describe('theme helpers', () => {
  it('defaults to light', () => {
    expect(loadThemeMode(null)).toBe('light');
    expect(loadThemeMode(memoryStorage())).toBe('light');
    expect(loadThemeMode(memoryStorage({ [THEME_KEY]: 'neon' }))).toBe('light');
  });

  it('round-trips each mode', () => {
    const s = memoryStorage();
    for (const m of ['light', 'dark', 'system'] as const) {
      saveThemeMode(s, m);
      expect(loadThemeMode(s)).toBe(m);
    }
  });

  it('survives a storage that throws', () => {
    const s = memoryStorage();
    s.getItem = () => {
      throw new Error('blocked');
    };
    s.setItem = () => {
      throw new Error('quota');
    };
    expect(loadThemeMode(s)).toBe('light');
    expect(() => saveThemeMode(s, 'dark')).not.toThrow();
  });

  it('resolves dark only for dark, or system with a dark OS', () => {
    expect(resolveDark('light', true)).toBeFalse();
    expect(resolveDark('dark', false)).toBeTrue();
    expect(resolveDark('system', true)).toBeTrue();
    expect(resolveDark('system', false)).toBeFalse();
  });

  it('applies the class and color-scheme', () => {
    const el = document.createElement('div');
    applyTheme(el, true);
    expect(el.classList.contains(DARK_CLASS)).toBeTrue();
    expect(el.style.colorScheme).toBe('dark');
    applyTheme(el, false);
    expect(el.classList.contains(DARK_CLASS)).toBeFalse();
    expect(el.style.colorScheme).toBe('light');
  });
});

describe('ThemeService', () => {
  const root = document.documentElement;

  beforeEach(() => localStorage.removeItem(THEME_KEY));
  afterEach(() => {
    localStorage.removeItem(THEME_KEY);
    applyTheme(root, false);
  });

  it('starts light, toggles to dark and saves it', () => {
    const svc = TestBed.inject(ThemeService);
    expect(svc.mode()).toBe('light');
    expect(root.classList.contains(DARK_CLASS)).toBeFalse();

    svc.toggle();
    TestBed.tick();
    expect(svc.mode()).toBe('dark');
    expect(root.classList.contains(DARK_CLASS)).toBeTrue();
    expect(localStorage.getItem(THEME_KEY)).toBe('dark');

    svc.toggle();
    TestBed.tick();
    expect(svc.mode()).toBe('light');
    expect(root.classList.contains(DARK_CLASS)).toBeFalse();
  });

  it('restores a saved choice', () => {
    localStorage.setItem(THEME_KEY, 'dark');
    TestBed.inject(ThemeService);
    expect(root.classList.contains(DARK_CLASS)).toBeTrue();
  });
});
