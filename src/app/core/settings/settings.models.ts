export interface ProxySettings {
  enabled: boolean;
  url: string;
}

export interface AppSettings {
  proxy: ProxySettings;
}

export const DEFAULT_PROXY_URL = 'http://127.0.0.1:8080';

export function defaultSettings(): AppSettings {
  return { proxy: { enabled: false, url: DEFAULT_PROXY_URL } };
}

/**
 * Mirrors the backend rule (§5.4): when enabled, the URL must parse with scheme http/https,
 * have a host and an explicit port. Returns an error message, or null when valid.
 */
export function validateProxy(proxy: ProxySettings): string | null {
  if (!proxy.enabled) {
    return null;
  }
  const raw = proxy.url.trim();
  if (raw === '') {
    return 'Proxy URL is required while the proxy is enabled';
  }
  let parsed: URL;
  try {
    parsed = new URL(raw);
  } catch {
    return 'Proxy URL is not a valid URL';
  }
  if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
    return 'Proxy URL must use http:// or https://';
  }
  if (parsed.hostname === '') {
    return 'Proxy URL must include a host';
  }
  // `URL.port` is '' for the scheme's default port even when written explicitly
  // (e.g. http://host:80), so also look for an explicit ":<digits>" after the host.
  const explicitPort = /^https?:\/\/(?:[^@/?#]*@)?(?:\[[^\]]*\]|[^:/?#]+):\d+(?:[/?#]|$)/i.test(raw);
  if (parsed.port === '' && !explicitPort) {
    return 'Proxy URL must include a port (e.g. http://127.0.0.1:8080)';
  }
  return null;
}
