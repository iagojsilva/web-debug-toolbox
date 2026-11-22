// Target scope: host patterns whose requests the proxy records (same rules as
// src-tauri/src/tools/proxy/scope.rs). An empty scope records everything.

export const MAX_SCOPE_PATTERNS = 200;

/**
 * Lower-cases a pattern and strips a scheme, path and port. Returns null when it is not a
 * host name, IP or `*` glob (e.g. `*.example.com`).
 */
export function normalizeScopePattern(raw: string): string | null {
  let p = raw.trim().toLowerCase();
  const scheme = p.indexOf('://');
  if (scheme >= 0) p = p.slice(scheme + 3);
  const cut = p.search(/[/?#]/);
  if (cut >= 0) p = p.slice(0, cut);
  if (p.startsWith('[')) {
    const end = p.indexOf(']');
    if (end >= 0) p = p.slice(0, end + 1);
  } else {
    const colon = p.lastIndexOf(':');
    if (colon >= 0) p = p.slice(0, colon);
  }
  if (p === '' || !/^[a-z0-9._*\-[\]:]+$/.test(p) || /^[*.]+$/.test(p)) return null;
  return p;
}

/** Glob match (`*` = any characters, dots included), case-insensitive. */
export function hostMatches(pattern: string, host: string): boolean {
  const re = new RegExp('^' + pattern.split('*').map(escapeRegex).join('.*') + '$', 'i');
  return re.test(host);
}

function escapeRegex(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

export function inScope(scope: readonly string[], host: string): boolean {
  return scope.length === 0 || scope.some((p) => hostMatches(p, host));
}

/** Host name of a URL (no port; IPv6 keeps its brackets, like the backend), or ''. */
export function hostnameOf(url: string): string {
  try {
    return new URL(url).hostname.toLowerCase();
  } catch {
    return '';
  }
}

/** `*.parent` for a host name with a parent domain (`api.example.com` → `*.example.com`,
 *  `example.com` → `*.example.com`); null for IPs and single-label hosts. */
export function subdomainPattern(host: string): string | null {
  if (host.startsWith('[') || /^\d+(\.\d+){3}$/.test(host)) return null;
  const labels = host.split('.').filter((l) => l !== '');
  if (labels.length < 2) return null;
  const parent = labels.length > 2 ? labels.slice(1) : labels;
  return '*.' + parent.join('.');
}
