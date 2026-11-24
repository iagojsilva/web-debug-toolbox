import { CapturedBody, CapturedRequest, CapturedResponse, ProxyEvent } from './proxy.models';
import {
  MAX_ENTRIES,
  applyEvent,
  emptyHistory,
  entryStatusLabel,
  failPending,
  formatClock,
  headerValue,
  indexOfKey,
  matchesFilter,
  splitUrl,
} from './proxy-history';

const noBody: CapturedBody = {
  sizeBytes: 0,
  text: null,
  isBinary: false,
  truncated: false,
  decodedFrom: null,
  decodeError: null,
};

export function req(id: number, url = `https://example.com/p/${id}?q=1`, method = 'GET'): CapturedRequest {
  return { id, startedAt: 0, method, url, headers: [{ name: 'Accept', value: '*/*' }], body: noBody };
}

export function resp(status: number, contentType = 'text/html'): CapturedResponse {
  return {
    status,
    headers: [{ name: 'content-type', value: contentType }],
    body: { ...noBody, sizeBytes: 10, text: 'hello' },
    durationMs: 12,
  };
}

const request = (id: number, url?: string, method?: string): ProxyEvent => ({
  type: 'request',
  request: req(id, url, method),
});

describe('proxy history', () => {
  it('formats request times as hh:mm:ss in Brazil time', () => {
    expect(formatClock(Date.UTC(2026, 10, 24, 15, 4, 5))).toBe('12:04:05');
    expect(formatClock(Date.UTC(2026, 10, 24, 2, 0, 9))).toBe('23:00:09'); // previous day there
    expect(formatClock(Date.UTC(2026, 0, 1, 3, 30, 0))).toBe('00:30:00'); // midnight is 00, not 24
  });

  it('fails pending entries when the proxy stops, keeping finished ones', () => {
    let h = applyEvent(emptyHistory(), request(1));
    h = applyEvent(h, request(2));
    h = applyEvent(h, { type: 'response', id: 2, response: resp(200) });
    h = failPending(h);
    expect(h.entries.map((e) => e.state)).toEqual(['failed', 'done']);
    expect(entryStatusLabel(h.entries[0])).toBe('ERR');
    expect(h.byId.size).toBe(0);
    expect(failPending(h)).toBe(h);
  });

  it('adds requests as pending entries with host and path', () => {
    const h = applyEvent(emptyHistory(), request(1));
    expect(h.entries.length).toBe(1);
    const e = h.entries[0];
    expect(e.key).toBe(1);
    expect(e.state).toBe('pending');
    expect(e.host).toBe('example.com');
    expect(e.path).toBe('/p/1?q=1');
    expect(e.hostname).toBe('example.com');
    expect(entryStatusLabel(e)).toBe('…');
  });

  it('completes entries with their response or failure', () => {
    let h = applyEvent(emptyHistory(), request(1));
    h = applyEvent(h, request(2));
    h = applyEvent(h, { type: 'response', id: 2, response: resp(404) });
    h = applyEvent(h, { type: 'failed', id: 1, error: 'refused', durationMs: 3, response: null });
    expect(h.entries[1].state).toBe('done');
    expect(h.entries[1].durationMs).toBe(12);
    expect(entryStatusLabel(h.entries[1])).toBe('404');
    expect(h.entries[0].state).toBe('failed');
    expect(h.entries[0].error).toBe('refused');
    expect(entryStatusLabel(h.entries[0])).toBe('ERR');
  });

  it('keeps the response of a failure that happened mid-body', () => {
    let h = applyEvent(emptyHistory(), request(1));
    h = applyEvent(h, { type: 'failed', id: 1, error: 'browser closed', durationMs: 3, response: resp(200) });
    expect(entryStatusLabel(h.entries[0])).toBe('200');
    expect(h.entries[0].state).toBe('failed');
  });

  it('ignores events for unknown ids', () => {
    const h = applyEvent(emptyHistory(), request(1));
    expect(applyEvent(h, { type: 'response', id: 9, response: resp(200) })).toBe(h);
  });

  it('keys stay unique when backend ids restart', () => {
    let h = applyEvent(emptyHistory(), request(1));
    h = { ...h, byId: new Map() }; // proxy restarted
    h = applyEvent(h, request(1));
    h = applyEvent(h, { type: 'response', id: 1, response: resp(201) });
    expect(h.entries.map((e) => e.key)).toEqual([1, 2]);
    expect(h.entries[0].state).toBe('pending');
    expect(h.entries[1].response?.status).toBe(201);
  });

  it(`drops the oldest entries past ${MAX_ENTRIES}`, () => {
    let h = emptyHistory();
    for (let i = 1; i <= MAX_ENTRIES + 2; i++) h = applyEvent(h, request(i));
    expect(h.entries.length).toBe(MAX_ENTRIES);
    expect(h.entries[0].key).toBe(3);
    expect(h.byId.has(1)).toBeFalse();
    expect(applyEvent(h, { type: 'response', id: 1, response: resp(200) })).toBe(h);
  });

  it('finds entries by key', () => {
    let h = emptyHistory(10);
    for (let i = 1; i <= 5; i++) h = applyEvent(h, request(i));
    expect(indexOfKey(h.entries, 12)).toBe(2);
    expect(indexOfKey(h.entries, 99)).toBe(-1);
    expect(indexOfKey([], 1)).toBe(-1);
  });

  it('filters on method, URL, status and error, all words required', () => {
    let h = applyEvent(emptyHistory(), request(1, 'https://api.test/login', 'POST'));
    h = applyEvent(h, { type: 'response', id: 1, response: resp(401) });
    const e = h.entries[0];
    expect(matchesFilter(e, '')).toBeTrue();
    expect(matchesFilter(e, 'post')).toBeTrue();
    expect(matchesFilter(e, 'API.test 401')).toBeTrue();
    expect(matchesFilter(e, 'login 500')).toBeFalse();
  });

  it('splits URLs and reads headers case-insensitively', () => {
    expect(splitUrl('http://h:8080/a?b')).toEqual({ host: 'h:8080', path: '/a?b' });
    expect(splitUrl('nonsense')).toEqual({ host: '', path: 'nonsense' });
    expect(headerValue([{ name: 'Content-Type', value: 'x' }], 'content-type')).toBe('x');
    expect(headerValue(undefined, 'a')).toBeNull();
  });
});
