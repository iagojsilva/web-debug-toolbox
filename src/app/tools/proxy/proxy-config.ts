// The Proxy tool's settings, kept in the webview's localStorage.
import { InjectionToken } from '@angular/core';
import { browserStorage } from '../../core/browser-storage';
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
    if (!raw) return { ...DEFAULT_PROXY_CONFIG };
    const r = JSON.parse(raw) as Record<string, unknown>;
    return {
      port: validPort(r['port']) ? r['port'] : DEFAULT_PROXY_CONFIG.port,
      acceptInvalidCerts:
        typeof r['acceptInvalidCerts'] === 'boolean' ? r['acceptInvalidCerts'] : DEFAULT_PROXY_CONFIG.acceptInvalidCerts,
    };
  } catch {
    return { ...DEFAULT_PROXY_CONFIG };
  }
}

export function saveProxyConfig(storage: Storage | null, config: ProxyConfig): void {
  try {
    storage?.setItem(PROXY_CONFIG_KEY, JSON.stringify(config));
  } catch {
    // Storage full or blocked: the config just isn't remembered.
  }
}
