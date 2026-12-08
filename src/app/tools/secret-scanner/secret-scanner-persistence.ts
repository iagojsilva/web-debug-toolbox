// Remembers recently scanned folders in the webview's localStorage, so they survive restarts and
// the user can click one to prefill the input. Pure functions plus an injection token; tests:
// secret-scanner-persistence.spec.ts.
import { InjectionToken } from '@angular/core';
import { browserStorage } from '../../core/browser-storage';

export const RECENT_PATHS_KEY = 'wdt.secretScanner.recentPaths';

/** How many recent paths to keep. */
export const MAX_RECENT_PATHS = 8;

/** Where recent paths are saved; tests provide their own (or null to disable saving). */
export const SECRET_SCANNER_STORAGE = new InjectionToken<Storage | null>('SECRET_SCANNER_STORAGE', {
  providedIn: 'root',
  factory: browserStorage,
});

/** Reads the saved recent paths; `[]` when nothing usable is saved. */
export function loadRecentPaths(storage: Storage | null): string[] {
  let raw: unknown;
  try {
    const text = storage?.getItem(RECENT_PATHS_KEY);
    if (!text) return [];
    raw = JSON.parse(text);
  } catch {
    return [];
  }
  if (!Array.isArray(raw)) return [];
  return raw.filter((p): p is string => typeof p === 'string' && p.trim().length > 0).slice(0, MAX_RECENT_PATHS);
}

/** Saves recent paths. Failures (storage full or blocked) are ignored. */
export function saveRecentPaths(storage: Storage | null, paths: string[]): void {
  try {
    storage?.setItem(RECENT_PATHS_KEY, JSON.stringify(paths));
  } catch {
    // ignore
  }
}

/** Returns a new list with `path` moved to the front, de-duplicated and capped at `max`. */
export function addRecentPath(existing: readonly string[], path: string, max = MAX_RECENT_PATHS): string[] {
  const trimmed = path.trim();
  if (!trimmed) return [...existing];
  return [trimmed, ...existing.filter((p) => p !== trimmed)].slice(0, max);
}
