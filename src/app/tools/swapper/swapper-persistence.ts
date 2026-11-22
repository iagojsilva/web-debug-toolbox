// Swapper slots and options, kept in the webview's localStorage.
import { InjectionToken } from '@angular/core';
import { browserStorage } from '../../core/browser-storage';
import { DEFAULT_SWAPPER_OPTIONS, Slot, SwapRequest, SwapperOptions } from './swapper.models';

export const SWAPPER_KEY = 'wdt.swapper';

export const SWAPPER_STORAGE = new InjectionToken<Storage | null>('SWAPPER_STORAGE', {
  providedIn: 'root',
  factory: browserStorage,
});

export interface SavedSwapper {
  slots: Record<Slot, SwapRequest | null>;
  base: Slot;
  checked: string[];
  options: SwapperOptions;
}

export function emptySwapper(): SavedSwapper {
  return { slots: { A: null, B: null }, base: 'A', checked: [], options: { ...DEFAULT_SWAPPER_OPTIONS } };
}

const str = (v: unknown): v is string => typeof v === 'string';

function loadRequest(v: unknown): SwapRequest | null {
  if (!v || typeof v !== 'object') return null;
  const r = v as Record<string, unknown>;
  if (!str(r['method']) || !str(r['url']) || !Array.isArray(r['headers'])) return null;
  const headers = r['headers'].filter(
    (h): h is { name: string; value: string } =>
      !!h && typeof h === 'object' && str((h as Record<string, unknown>)['name']) && str((h as Record<string, unknown>)['value']),
  );
  return {
    method: r['method'],
    url: r['url'],
    headers: headers.map((h) => ({ name: h.name, value: h.value })),
    body: str(r['body']) ? r['body'] : null,
    bodyNote: str(r['bodyNote']) ? r['bodyNote'] : null,
  };
}

export function loadSwapper(storage: Storage | null): SavedSwapper {
  const out = emptySwapper();
  try {
    const raw = storage?.getItem(SWAPPER_KEY);
    if (!raw) return out;
    const r = JSON.parse(raw) as Record<string, unknown>;
    const slots = (r['slots'] ?? {}) as Record<string, unknown>;
    out.slots = { A: loadRequest(slots['A']), B: loadRequest(slots['B']) };
    if (r['base'] === 'A' || r['base'] === 'B') out.base = r['base'];
    if (Array.isArray(r['checked'])) out.checked = r['checked'].filter(str);
    const o = (r['options'] ?? {}) as Record<string, unknown>;
    if (typeof o['followRedirects'] === 'boolean') out.options.followRedirects = o['followRedirects'];
    if (typeof o['acceptInvalidCerts'] === 'boolean') out.options.acceptInvalidCerts = o['acceptInvalidCerts'];
  } catch {
    return emptySwapper();
  }
  return out;
}

export function saveSwapper(storage: Storage | null, state: SavedSwapper): void {
  try {
    storage?.setItem(SWAPPER_KEY, JSON.stringify(state));
  } catch {
    // Too big for localStorage or blocked: not remembered.
  }
}
