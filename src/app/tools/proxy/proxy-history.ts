// Pure history logic for the Proxy tool (no Angular imports, easy to test).
import { hostnameOf } from './proxy-scope';
import { CapturedRequest, HeaderPair, ProxyEntry, ProxyEvent } from './proxy.models';

/** Oldest entries are dropped past this. */
export const MAX_ENTRIES = 5000;

export interface History {
  entries: ProxyEntry[];
  /** Backend id -> entry key, for the current proxy run. */
  byId: Map<number, number>;
  nextKey: number;
}

export function emptyHistory(nextKey = 1): History {
  return { entries: [], byId: new Map(), nextKey };
}

export function splitUrl(url: string): { host: string; path: string } {
  try {
    const u = new URL(url);
    return { host: u.host, path: u.pathname + u.search };
  } catch {
    return { host: '', path: url };
  }
}

export function newEntry(key: number, request: CapturedRequest): ProxyEntry {
  return {
    key,
    id: request.id,
    request,
    ...splitUrl(request.url),
    hostname: hostnameOf(request.url),
    response: null,
    error: null,
    durationMs: null,
    state: 'pending',
  };
}

/** Applies one backend event; returns a new History (or the same one when nothing changed). */
export function applyEvent(h: History, event: ProxyEvent): History {
  if (event.type === 'request') {
    const entry = newEntry(h.nextKey, event.request);
    let entries = [...h.entries, entry];
    const byId = new Map(h.byId);
    byId.set(event.request.id, entry.key);
    if (entries.length > MAX_ENTRIES) {
      const dropped = entries.slice(0, entries.length - MAX_ENTRIES);
      entries = entries.slice(entries.length - MAX_ENTRIES);
      for (const d of dropped) {
        if (byId.get(d.id) === d.key) byId.delete(d.id);
      }
    }
    return { entries, byId, nextKey: h.nextKey + 1 };
  }

  const key = h.byId.get(event.id);
  if (key === undefined) return h;
  const i = indexOfKey(h.entries, key);
  if (i < 0) return h;
  const old = h.entries[i];
  const updated: ProxyEntry =
    event.type === 'response'
      ? { ...old, response: event.response, durationMs: event.response.durationMs, state: 'done' }
      : { ...old, response: event.response, error: event.error, durationMs: event.durationMs, state: 'failed' };
  const entries = h.entries.slice();
  entries[i] = updated;
  return { ...h, entries };
}

/** Marks entries still waiting for a response as failed: the proxy stopped, none will come. */
export function failPending(h: History, error = 'Proxy stopped before the response arrived'): History {
  if (!h.entries.some((e) => e.state === 'pending')) return h;
  const entries = h.entries.map((e) => (e.state === 'pending' ? { ...e, state: 'failed' as const, error } : e));
  return { ...h, entries, byId: new Map() };
}

/** Entries are sorted by key, so a binary search finds one. */
export function indexOfKey(entries: readonly ProxyEntry[], key: number): number {
  let lo = 0;
  let hi = entries.length - 1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    const k = entries[mid].key;
    if (k === key) return mid;
    if (k < key) lo = mid + 1;
    else hi = mid - 1;
  }
  return -1;
}

/** Case-insensitive match on method, URL, status and error; every space-separated word must match. */
export function matchesFilter(entry: ProxyEntry, filter: string): boolean {
  const words = filter.toLowerCase().split(/\s+/).filter((w) => w !== '');
  if (words.length === 0) return true;
  const hay = [
    entry.request.method,
    entry.request.url,
    entry.response ? String(entry.response.status) : '',
    entry.error ?? '',
  ]
    .join(' ')
    .toLowerCase();
  return words.every((w) => hay.includes(w));
}

export function headerValue(headers: readonly HeaderPair[] | undefined, name: string): string | null {
  const n = name.toLowerCase();
  return headers?.find((h) => h.name.toLowerCase() === n)?.value ?? null;
}

/** Time zone of the history's clock column (Brasília time). */
export const CLOCK_TIME_ZONE = 'America/Sao_Paulo';

const clockFormat = new Intl.DateTimeFormat('en-GB', {
  timeZone: CLOCK_TIME_ZONE,
  hour: '2-digit',
  minute: '2-digit',
  second: '2-digit',
  hourCycle: 'h23',
});

/** `hh:mm:ss` (24 h) in Brazil time of a unix-ms timestamp. */
export function formatClock(unixMs: number): string {
  return clockFormat.format(unixMs);
}

/** Tag text: status code, "…" while pending, "ERR" when failed without a response. */
export function entryStatusLabel(e: ProxyEntry): string {
  if (e.response) return String(e.response.status);
  return e.state === 'pending' ? '…' : 'ERR';
}
