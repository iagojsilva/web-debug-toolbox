// The Proxy tool's settings, kept in the webview's localStorage.
import { InjectionToken } from '@angular/core';
import { browserStorage } from '../../core/browser-storage';
import { MAX_SCOPE_PATTERNS, normalizeScopePattern } from './proxy-scope';
import { DEFAULT_PROXY_CONFIG, ProxyConfig } from './proxy.models';

export const PROXY_CONFIG_KEY = 'wdt.proxy.config';

/** Storage for the config (tests provide an in-memory one). */
export const PROXY_STORAGE = new InjectionToken<Storage | null>('PROXY_STORAGE', {
  providedIn: 'root',
  factory: browserStorage,
});

export function validPort(port: unknown): port is number {
  return typeof port === 'number' && Number.isInteger(port) && port >= 1 && port <= 65535;
}

export function loadProxyConfig(storage: Storage | null): ProxyConfig {
  try {
    const raw = storage?.getItem(PROXY_CONFIG_KEY);
    if (!raw) return { ...DEFAULT_PROXY_CONFIG, scope: [] };
    const r = JSON.parse(raw) as Record<string, unknown>;
    return {
      port: validPort(r['port']) ? r['port'] : DEFAULT_PROXY_CONFIG.port,
      acceptInvalidCerts:
        typeof r['acceptInvalidCerts'] === 'boolean' ? r['acceptInvalidCerts'] : DEFAULT_PROXY_CONFIG.acceptInvalidCerts,
      scope: loadScope(r['scope']),
    };
  } catch {
    return { ...DEFAULT_PROXY_CONFIG, scope: [] };
  }
}

/** Valid, normalized, unique patterns from a saved value (anything else is dropped). */
function loadScope(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  const out: string[] = [];
  for (const v of value) {
    const p = typeof v === 'string' ? normalizeScopePattern(v) : null;
    if (p !== null && !out.includes(p) && out.length < MAX_SCOPE_PATTERNS) out.push(p);
  }
  return out;
}

export function saveProxyConfig(storage: Storage | null, config: ProxyConfig): void {
  try {
    storage?.setItem(PROXY_CONFIG_KEY, JSON.stringify(config));
  } catch {
    // Storage full or blocked: the config just isn't remembered.
  }
}
