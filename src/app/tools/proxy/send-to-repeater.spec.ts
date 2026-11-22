import { CapturedBody, CapturedRequest } from './proxy.models';
import { toRepeaterImport } from './send-to-repeater';

function body(text: string | null, extra: Partial<CapturedBody> = {}): CapturedBody {
  return {
    sizeBytes: text?.length ?? 0,
    text,
    isBinary: false,
    truncated: false,
    decodedFrom: null,
    decodeError: null,
    ...extra,
  };
}

function request(extra: Partial<CapturedRequest> = {}): CapturedRequest {
  return {
    id: 1,
    startedAt: 0,
    method: 'POST',
    url: 'https://api.test:8443/login?next=%2F',
    headers: [
      { name: 'host', value: 'api.test:8443' },
      { name: 'content-type', value: 'application/json' },
      { name: 'content-length', value: '15' },
      { name: 'cookie', value: 'sid=abc' },
      { name: 'accept-encoding', value: 'gzip, br' },
      { name: 'connection', value: 'keep-alive' },
    ],
    body: body('{"user":"adm"}'),
    ...extra,
  };
}

describe('toRepeaterImport', () => {
  it('copies method, URL, body and the headers that matter', () => {
    const imp = toRepeaterImport(request());
    expect(imp.method).toBe('POST');
    expect(imp.url).toBe('https://api.test:8443/login?next=%2F');
    expect(imp.body).toBe('{"user":"adm"}');
    expect(imp.headers).toEqual([
      { name: 'content-type', value: 'application/json' },
      { name: 'cookie', value: 'sid=abc' },
    ]);
    expect(imp.options).toEqual({});
    expect(imp.warnings).toEqual(['Accept-Encoding was dropped so the repeater can decompress responses itself']);
  });

  it('keeps a Host header that differs from the URL', () => {
    const imp = toRepeaterImport(request({ headers: [{ name: 'Host', value: 'internal.test' }] }));
    expect(imp.headers).toEqual([{ name: 'Host', value: 'internal.test' }]);
  });

  it('GET has no body', () => {
    const imp = toRepeaterImport(request({ method: 'GET', body: body(null) }));
    expect(imp.method).toBe('GET');
    expect(imp.body).toBeNull();

    const withBody = toRepeaterImport(request({ method: 'GET' }));
    expect(withBody.body).toBeNull();
    expect(withBody.warnings).toContain('The request body was dropped: GET requests are sent without a body');
  });

  it('replaces unsupported methods', () => {
    const trace = toRepeaterImport(request({ method: 'TRACE' }));
    expect(trace.method).toBe('POST');
    expect(trace.body).toBe('{"user":"adm"}');
    expect(trace.warnings[0]).toContain('TRACE');

    const connect = toRepeaterImport(request({ method: 'CONNECT', body: body(null) }));
    expect(connect.method).toBe('GET');
  });

  it('keeps PUT, PATCH, HEAD and OPTIONS', () => {
    expect(toRepeaterImport(request({ method: 'PUT' })).body).toBe('{"user":"adm"}');
    expect(toRepeaterImport(request({ method: 'PATCH' })).method).toBe('PATCH');
    const head = toRepeaterImport(request({ method: 'HEAD', body: body(null) }));
    expect([head.method, head.body]).toEqual(['HEAD', null]);
    const options = toRepeaterImport(request({ method: 'OPTIONS' }));
    expect(options.method).toBe('OPTIONS');
    expect(options.warnings).toContain('The request body was dropped: OPTIONS requests are sent without a body');
  });

  it('keeps DELETE with its body', () => {
    const imp = toRepeaterImport(request({ method: 'DELETE' }));
    expect(imp.method).toBe('DELETE');
    expect(imp.body).toBe('{"user":"adm"}');
  });

  it('drops binary or undecodable bodies and notes cut ones', () => {
    const bin = toRepeaterImport(request({ body: body(null, { sizeBytes: 10, isBinary: true }) }));
    expect(bin.body).toBeNull();
    expect(bin.warnings).toContain('The request body was dropped: it is binary');

    const zstd = toRepeaterImport(
      request({ body: body(null, { sizeBytes: 10, decodeError: 'zstd-encoded body is not decoded for display' }) }),
    );
    expect(zstd.warnings.some((w) => w.includes('zstd'))).toBeTrue();

    const cut = toRepeaterImport(request({ body: body('abc', { sizeBytes: 5_000_000, truncated: true }) }));
    expect(cut.body).toBe('abc');
    expect(cut.warnings).toContain('The request body was cut to 1 MiB');
  });

  it('sends a decoded body without its Content-Encoding', () => {
    const imp = toRepeaterImport(
      request({
        headers: [{ name: 'Content-Encoding', value: 'gzip' }],
        body: body('plain', { sizeBytes: 30, decodedFrom: 'gzip' }),
      }),
    );
    expect(imp.headers).toEqual([]);
    expect(imp.body).toBe('plain');
    expect(imp.warnings[0]).toContain('gzip');
  });
});
