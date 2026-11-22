import { applySwaps, buildSwapItems, differingKeys, extractParts, splitUrl } from './swap-parts';
import { SwapItem, SwapRequest } from './swapper.models';

export function swapReq(extra: Partial<SwapRequest> = {}): SwapRequest {
  return { method: 'GET', url: 'https://app.test/', headers: [], body: null, bodyNote: null, ...extra };
}

const alice = swapReq({
  method: 'POST',
  url: 'https://app.test/users/1/orders?view=full&id=1&tag=a&tag=b#top',
  headers: [
    { name: 'Host', value: 'app.test' },
    { name: 'Cookie', value: 'session=alice; theme=dark' },
    { name: 'X-CSRF', value: 'tA' },
    { name: 'Accept', value: '*/*' },
    { name: 'Content-Type', value: 'application/x-www-form-urlencoded' },
    { name: 'Content-Length', value: '20' },
  ],
  body: 'user=alice&amount=10',
});

const bob = swapReq({
  method: 'GET',
  url: 'https://app.test/users/2/orders?id=2&tag=a&debug',
  headers: [
    { name: 'cookie', value: 'session=bob; lang=en' },
    { name: 'x-csrf', value: 'tB' },
    { name: 'Accept', value: '*/*' },
    { name: 'Authorization', value: 'Bearer B' },
    { name: 'Content-Type', value: 'application/x-www-form-urlencoded' },
  ],
  body: 'user=bob',
});

function item(items: SwapItem[], key: string): SwapItem {
  const i = items.find((x) => x.key === key);
  if (!i) throw new Error(`no item ${key}: ${items.map((x) => x.key).join(', ')}`);
  return i;
}

describe('swap parts', () => {
  it('splits URLs without re-encoding them', () => {
    expect(splitUrl('https://h.test:8443/a/%2e/b/?x=%20#f')).toEqual({
      origin: 'https://h.test:8443',
      segments: ['a', '%2e', 'b', ''],
      query: 'x=%20',
      hash: '#f',
    });
    expect(splitUrl('https://h.test')).toEqual({ origin: 'https://h.test', segments: [], query: null, hash: '' });
  });

  it('extracts path segments, query, cookies, headers and form fields', () => {
    const parts = extractParts(alice);
    const by = (kind: string) => parts.filter((p) => p.kind === kind).map((p) => `${p.name}=${p.value}`);
    expect(by('path')).toEqual(['1=users', '2=1', '3=orders']);
    expect(by('query')).toEqual(['view=full', 'id=1', 'tag=a', 'tag=b']);
    expect(by('cookie')).toEqual(['session=alice', 'theme=dark']);
    // Host, Cookie and Content-Length are not offered as headers.
    expect(by('header')).toEqual(['X-CSRF=tA', 'Accept=*/*', 'Content-Type=application/x-www-form-urlencoded']);
    expect(by('body')).toEqual(['user=alice', 'amount=10']);
    expect(parts.filter((p) => p.name === 'tag').map((p) => p.key)).toEqual(['query|tag|0', 'query|tag|1']);
  });

  it('extracts top-level JSON keys', () => {
    const parts = extractParts(swapReq({ body: '{"id":7,"name":"x","tags":[1]}' }));
    expect(parts.map((p) => [p.key, p.value, p.json])).toEqual([
      ['body|id|0', '7', true],
      ['body|name|0', '"x"', true],
      ['body|tags|0', '[1]', true],
    ]);
    // Not form or a JSON object: no body fields.
    expect(extractParts(swapReq({ body: '[1,2]' }))).toEqual([]);
    expect(extractParts(swapReq({ body: 'plain text' }))).toEqual([]);
  });

  it('matches names between the requests', () => {
    const items = buildSwapItems(alice, bob);
    expect(item(items, 'path|1|0').status).toBe('differs');
    expect(item(items, 'path|0|0').status).toBe('same');
    expect(item(items, 'query|id|0')).toEqual(jasmine.objectContaining({ status: 'differs' }));
    expect(item(items, 'query|view|0').status).toBe('remove');
    expect(item(items, 'query|tag|1').status).toBe('remove');
    expect(item(items, 'query|debug|0').status).toBe('add');
    expect(item(items, 'cookie|session|0').status).toBe('differs');
    expect(item(items, 'cookie|lang|0').status).toBe('add');
    // Header names match case-insensitively.
    expect(item(items, 'header|x-csrf|0').other?.value).toBe('tB');
    expect(item(items, 'header|accept|0').status).toBe('same');
    expect(item(items, 'header|authorization|0').status).toBe('add');
    expect(item(items, 'body|amount|0').status).toBe('remove');
    // Kinds stay grouped in table order.
    const kinds = items.map((i) => i.kind);
    expect(kinds).toEqual([...kinds].sort((a, b) => order(a) - order(b)));
    expect(differingKeys(items)).toContain('cookie|session|0');
    expect(differingKeys(items)).not.toContain('query|debug|0');
  });

  it('only pairs path segments present in both', () => {
    const items = buildSwapItems(swapReq({ url: 'https://a.test/x/y/z' }), swapReq({ url: 'https://a.test/x/q' }));
    expect(items.filter((i) => i.kind === 'path').map((i) => [i.key, i.status])).toEqual([
      ['path|0|0', 'same'],
      ['path|1|0', 'differs'],
    ]);
  });

  it('applies nothing when nothing is checked', () => {
    const items = buildSwapItems(alice, bob);
    expect(applySwaps(alice, items, new Set())).toEqual(alice);
  });

  it('swaps, adds and removes the checked values only', () => {
    const items = buildSwapItems(alice, bob);
    const out = applySwaps(
      alice,
      items,
      new Set([
        'path|1|0',
        'query|id|0',
        'query|view|0',
        'query|debug|0',
        'cookie|session|0',
        'cookie|lang|0',
        'header|x-csrf|0',
        'header|authorization|0',
        'body|user|0',
      ]),
    );
    expect(out.method).toBe('POST'); // the base's
    expect(out.url).toBe('https://app.test/users/2/orders?id=2&tag=a&tag=b&debug#top');
    expect(out.headers).toEqual([
      { name: 'Host', value: 'app.test' },
      { name: 'Cookie', value: 'session=bob; theme=dark; lang=en' },
      { name: 'X-CSRF', value: 'tB' },
      { name: 'Accept', value: '*/*' },
      { name: 'Content-Type', value: 'application/x-www-form-urlencoded' },
      { name: 'Content-Length', value: '20' },
      { name: 'Authorization', value: 'Bearer B' },
    ]);
    expect(out.body).toBe('user=bob&amount=10');
    // The input is not modified.
    expect(alice.headers[1].value).toBe('session=alice; theme=dark');
  });

  it('removes the Cookie header when every cookie is removed, and adds one when needed', () => {
    const noCookies = swapReq({ headers: [{ name: 'Accept', value: '*/*' }] });
    const withCookie = swapReq({ headers: [{ name: 'Cookie', value: 'sid=1' }] });
    let items = buildSwapItems(withCookie, noCookies);
    expect(applySwaps(withCookie, items, new Set(['cookie|sid|0'])).headers).toEqual([]);

    items = buildSwapItems(noCookies, withCookie);
    expect(applySwaps(noCookies, items, new Set(['cookie|sid|0'])).headers).toEqual([
      { name: 'Accept', value: '*/*' },
      { name: 'Cookie', value: 'sid=1' },
    ]);
  });

  it('swaps JSON fields, including from a form body', () => {
    const base = swapReq({ method: 'PUT', body: '{"id": 1, "role": "user", "keep": true}' });
    const other = swapReq({ body: '{"id":2,"role":"admin","extra":{"a":1}}' });
    let items = buildSwapItems(base, other);
    let out = applySwaps(base, items, new Set(['body|id|0', 'body|extra|0', 'body|keep|0']));
    expect(JSON.parse(out.body!)).toEqual({ id: 2, role: 'user', extra: { a: 1 } });

    const form = swapReq({
      headers: [{ name: 'Content-Type', value: 'application/x-www-form-urlencoded' }],
      body: 'role=super%20admin',
    });
    items = buildSwapItems(base, form);
    out = applySwaps(base, items, new Set(['body|role|0']));
    expect(JSON.parse(out.body!).role).toBe('super admin');

    // And a JSON value into a form body.
    items = buildSwapItems(form, other);
    out = applySwaps(form, items, new Set(['body|role|0']));
    expect(out.body).toBe('role=admin');
  });
});

function order(kind: string): number {
  return ['path', 'query', 'cookie', 'header', 'body'].indexOf(kind);
}
