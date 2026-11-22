// Pure Swapper logic: split a request into swappable parts, match them between the base and the
// other request, and build the request to fire. No Angular imports. Tests: swap-parts.spec.ts.
import { HeaderPair, Part, PartKind, SwapItem, SwapRequest } from './swapper.models';

/**
 * Headers not offered for swapping: Cookie is split into cookies, and these are managed by the
 * HTTP client (the backend drops them; Host only when it repeats the URL).
 */
const NOT_SWAPPABLE = new Set([
  'cookie',
  'host',
  'content-length',
  'connection',
  'keep-alive',
  'proxy-connection',
  'proxy-authorization',
  'te',
  'trailer',
  'transfer-encoding',
  'upgrade',
  'accept-encoding',
]);

const FORM_TYPE = 'application/x-www-form-urlencoded';

interface Pair {
  name: string;
  value: string;
  bare: boolean;
}

/** `a=1&b&c=` → pairs (raw, still percent-encoded); empty pieces are skipped. */
export function splitPairs(text: string): Pair[] {
  return text
    .split('&')
    .filter((p) => p !== '')
    .map((p) => {
      const eq = p.indexOf('=');
      return eq < 0 ? { name: p, value: '', bare: true } : { name: p.slice(0, eq), value: p.slice(eq + 1), bare: false };
    });
}

export function joinPairs(pairs: readonly Pair[]): string {
  return pairs.map((p) => (p.bare && p.value === '' ? p.name : `${p.name}=${p.value}`)).join('&');
}

/** Cookie header(s) → name/value pairs, in order. */
export function splitCookies(headers: readonly HeaderPair[]): Pair[] {
  return headers
    .filter((h) => h.name.toLowerCase() === 'cookie')
    .flatMap((h) => h.value.split(';'))
    .map((c) => c.trim())
    .filter((c) => c !== '')
    .map((c) => {
      const eq = c.indexOf('=');
      return eq < 0 ? { name: c, value: '', bare: true } : { name: c.slice(0, eq).trim(), value: c.slice(eq + 1).trim(), bare: false };
    });
}

function joinCookies(pairs: readonly Pair[]): string {
  return pairs.map((p) => (p.bare && p.value === '' ? p.name : `${p.name}=${p.value}`)).join('; ');
}

export function headerValue(headers: readonly HeaderPair[], name: string): string | null {
  const n = name.toLowerCase();
  return headers.find((h) => h.name.toLowerCase() === n)?.value ?? null;
}

type BodyFormat = 'form' | 'json' | null;

/** How the body's fields can be read: form-encoded, a JSON object, or not at all. */
export function bodyFormat(req: SwapRequest): BodyFormat {
  if (req.body === null || req.body.trim() === '') return null;
  const ct = (headerValue(req.headers, 'content-type') ?? '').split(';')[0].trim().toLowerCase();
  if (ct === FORM_TYPE) return 'form';
  if (jsonObject(req.body) !== null) return 'json';
  return null;
}

function jsonObject(text: string): Record<string, unknown> | null {
  try {
    const v: unknown = JSON.parse(text);
    return v !== null && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : null;
  } catch {
    return null;
  }
}

interface UrlPieces {
  /** scheme://host[:port] */
  origin: string;
  /** Path split on "/" after the leading slash (empty strings kept, e.g. for a trailing slash). */
  segments: string[];
  query: string | null;
  hash: string;
}

/** Splits the URL text itself (not `new URL`, which would re-encode it). */
export function splitUrl(url: string): UrlPieces {
  const m = /^([a-z][a-z0-9+.-]*:\/\/[^/?#]*)([^?#]*)(\?[^#]*)?(#.*)?$/i.exec(url);
  if (!m) return { origin: url, segments: [], query: null, hash: '' };
  const path = m[2] ?? '';
  return {
    origin: m[1],
    segments: path === '' || path === '/' ? [] : path.slice(1).split('/'),
    query: m[3] === undefined ? null : m[3].slice(1),
    hash: m[4] ?? '',
  };
}

function joinUrl(p: UrlPieces): string {
  const path = '/' + p.segments.join('/');
  const query = p.query === null || p.query === '' ? '' : '?' + p.query;
  return p.origin + path + query + p.hash;
}

/** Adds `key` and the occurrence of the name to raw parts. */
function keyed(kind: PartKind, items: { name: string; match: string; value: string; bare?: boolean; json?: boolean }[]): Part[] {
  const seen = new Map<string, number>();
  return items.map((i) => {
    const n = seen.get(i.match) ?? 0;
    seen.set(i.match, n + 1);
    const part: Part = { kind, name: i.name, key: `${kind}|${i.match}|${n}`, value: i.value };
    if (i.bare) part.bare = true;
    if (i.json) part.json = true;
    return part;
  });
}

/** Every swappable value of a request, in request order, grouped by kind. */
export function extractParts(req: SwapRequest): Part[] {
  const url = splitUrl(req.url);
  const path = keyed(
    'path',
    url.segments
      .map((s, i) => ({ name: String(i + 1), match: String(i), value: s }))
      .filter((s) => s.value !== ''),
  );
  const query = keyed(
    'query',
    splitPairs(url.query ?? '').map((p) => ({ name: p.name, match: p.name, value: p.value, bare: p.bare })),
  );
  const cookies = keyed(
    'cookie',
    splitCookies(req.headers).map((p) => ({ name: p.name, match: p.name, value: p.value, bare: p.bare })),
  );
  const headers = keyed(
    'header',
    req.headers
      .filter((h) => !NOT_SWAPPABLE.has(h.name.toLowerCase()))
      .map((h) => ({ name: h.name, match: h.name.toLowerCase(), value: h.value })),
  );
  let body: Part[] = [];
  const format = bodyFormat(req);
  if (format === 'form') {
    body = keyed('body', splitPairs(req.body!).map((p) => ({ name: p.name, match: p.name, value: p.value, bare: p.bare })));
  } else if (format === 'json') {
    body = keyed(
      'body',
      Object.entries(jsonObject(req.body!)!).map(([k, v]) => ({ name: k, match: k, value: JSON.stringify(v), json: true })),
    );
  }
  return [...path, ...query, ...cookies, ...headers, ...body];
}

/**
 * Rows of the swap table: base parts in order (with the other's value when it has the same name),
 * then names found only in the other request. Path segments only pair up by position, so a
 * segment that exists in only one of the requests is not offered.
 */
export function buildSwapItems(base: SwapRequest, other: SwapRequest): SwapItem[] {
  const baseParts = extractParts(base);
  const otherParts = extractParts(other);
  const otherByKey = new Map(otherParts.map((p) => [p.key, p]));
  const baseKeys = new Set(baseParts.map((p) => p.key));
  const items: SwapItem[] = [];
  for (const b of baseParts) {
    const o = otherByKey.get(b.key) ?? null;
    if (b.kind === 'path' && o === null) continue;
    items.push({
      key: b.key,
      kind: b.kind,
      name: b.name,
      base: b,
      other: o,
      status: o === null ? 'remove' : sameValue(b, o) ? 'same' : 'differs',
    });
  }
  for (const o of otherParts) {
    if (baseKeys.has(o.key) || o.kind === 'path') continue;
    items.push({ key: o.key, kind: o.kind, name: o.name, base: null, other: o, status: 'add' });
  }
  const order: PartKind[] = ['path', 'query', 'cookie', 'header', 'body'];
  return items.sort((a, b) => order.indexOf(a.kind) - order.indexOf(b.kind));
}

function sameValue(a: Part, b: Part): boolean {
  return a.value === b.value && !!a.json === !!b.json;
}

/**
 * The base request with the checked items applied: `differs`/`same` take the other's value,
 * `add` appends the other's value, `remove` drops the base's. Parts of a kind with nothing checked
 * are left byte for byte as they were.
 */
export function applySwaps(base: SwapRequest, items: readonly SwapItem[], checked: ReadonlySet<string>): SwapRequest {
  const chosen = items.filter((i) => checked.has(i.key));
  const of = (kind: PartKind) => chosen.filter((i) => i.kind === kind);
  let url = base.url;
  let headers = base.headers.map((h) => ({ ...h }));
  let body = base.body;

  // URL: path segments and query parameters.
  const pathSwaps = of('path');
  const querySwaps = of('query');
  if (pathSwaps.length > 0 || querySwaps.length > 0) {
    const pieces = splitUrl(base.url);
    for (const s of pathSwaps) {
      if (s.other) pieces.segments[Number(s.key.split('|')[1])] = s.other.value;
    }
    if (querySwaps.length > 0) {
      pieces.query = joinPairs(applyToPairs('query', splitPairs(pieces.query ?? ''), (n) => n, querySwaps));
    }
    url = joinUrl(pieces);
  }

  // Cookies: rebuilt into one Cookie header where the first one was.
  const cookieSwaps = of('cookie');
  if (cookieSwaps.length > 0) {
    const cookies = applyToPairs('cookie', splitCookies(base.headers), (n) => n, cookieSwaps);
    const firstAt = headers.findIndex((h) => h.name.toLowerCase() === 'cookie');
    const name = firstAt >= 0 ? headers[firstAt].name : 'Cookie';
    const rest = headers.filter((h) => h.name.toLowerCase() !== 'cookie');
    if (cookies.length > 0) {
      const at = firstAt >= 0 ? headers.slice(0, firstAt).filter((h) => h.name.toLowerCase() !== 'cookie').length : rest.length;
      rest.splice(at, 0, { name, value: joinCookies(cookies) });
    }
    headers = rest;
  }

  // Headers.
  const headerSwaps = of('header');
  if (headerSwaps.length > 0) {
    const seen = new Map<string, number>();
    const out: HeaderPair[] = [];
    for (const h of headers) {
      const lower = h.name.toLowerCase();
      if (NOT_SWAPPABLE.has(lower)) {
        out.push(h);
        continue;
      }
      const n = seen.get(lower) ?? 0;
      seen.set(lower, n + 1);
      const swap = headerSwaps.find((s) => s.key === `header|${lower}|${n}`);
      if (!swap) out.push(h);
      else if (swap.status !== 'remove' && swap.other) out.push({ name: h.name, value: swap.other.value });
    }
    for (const s of headerSwaps) {
      if (s.status === 'add' && s.other) out.push({ name: s.other.name, value: s.other.value });
    }
    headers = out;
  }

  // Body fields.
  const bodySwaps = of('body');
  const format = bodyFormat(base);
  if (bodySwaps.length > 0 && format === 'form') {
    const pairs = splitPairs(base.body!).map((p) => ({ ...p }));
    const asForm = bodySwaps.map((s) => (s.other?.json ? { ...s, other: { ...s.other, value: formValue(s.other.value) } } : s));
    body = joinPairs(applyToPairs('body', pairs, (n) => n, asForm));
  } else if (bodySwaps.length > 0 && format === 'json') {
    const obj = jsonObject(base.body!)!;
    for (const s of bodySwaps) {
      if (s.status === 'remove') delete obj[s.name];
      else if (s.other) obj[s.other.name] = s.other.json ? JSON.parse(s.other.value) : decodeFormValue(s.other.value);
    }
    body = JSON.stringify(obj);
  }

  return { ...base, url, headers, body };
}

/** Applies swaps to name/value pairs matched by name + occurrence; additions go last. */
function applyToPairs(kind: PartKind, pairs: Pair[], match: (name: string) => string, swaps: readonly SwapItem[]): Pair[] {
  const seen = new Map<string, number>();
  const out: Pair[] = [];
  for (const p of pairs) {
    const m = match(p.name);
    const n = seen.get(m) ?? 0;
    seen.set(m, n + 1);
    const swap = swaps.find((s) => s.key === `${kind}|${m}|${n}`);
    if (!swap) out.push(p);
    else if (swap.status !== 'remove' && swap.other) out.push({ name: p.name, value: swap.other.value, bare: !!swap.other.bare });
  }
  for (const s of swaps) {
    if (s.status === 'add' && s.other) out.push({ name: s.other.name, value: s.other.value, bare: !!s.other.bare });
  }
  return out;
}

/** A JSON field value put into a form: strings as themselves, anything else as JSON text. */
function formValue(json: string): string {
  const v: unknown = JSON.parse(json);
  return encodeURIComponent(typeof v === 'string' ? v : json);
}

function decodeFormValue(raw: string): string {
  try {
    return decodeURIComponent(raw.replace(/\+/g, ' '));
  } catch {
    return raw;
  }
}

/** Keys of the rows where the values differ (what "Select all differing" checks). */
export function differingKeys(items: readonly SwapItem[]): string[] {
  return items.filter((i) => i.status === 'differs').map((i) => i.key);
}
