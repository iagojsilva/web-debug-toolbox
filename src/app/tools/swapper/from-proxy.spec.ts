import { CapturedRequest } from '../proxy/proxy.models';
import { fromCapturedRequest } from './from-proxy';

function captured(body: Partial<CapturedRequest['body']>, headers = [{ name: 'Content-Encoding', value: 'gzip' }]): CapturedRequest {
  return {
    id: 1,
    startedAt: 0,
    method: 'POST',
    url: 'https://a.test/x',
    headers,
    body: { sizeBytes: 0, text: null, isBinary: false, truncated: false, decodedFrom: null, decodeError: null, ...body },
  };
}

describe('fromCapturedRequest', () => {
  it('keeps method, URL, headers and text bodies', () => {
    const r = fromCapturedRequest(captured({ sizeBytes: 3, text: 'a=1' }, [{ name: 'Cookie', value: 's=1' }]));
    expect(r).toEqual({ method: 'POST', url: 'https://a.test/x', headers: [{ name: 'Cookie', value: 's=1' }], body: 'a=1', bodyNote: null });
  });

  it('notes bodies it cannot keep', () => {
    expect(fromCapturedRequest(captured({ sizeBytes: 9, isBinary: true })).bodyNote).toContain('binary');
    expect(fromCapturedRequest(captured({ sizeBytes: 9, decodeError: 'zstd is not decoded' })).bodyNote).toBe('zstd is not decoded');
    const cut = fromCapturedRequest(captured({ sizeBytes: 9e6, text: 'abc', truncated: true }));
    expect([cut.body, cut.bodyNote]).toEqual(['abc', 'The body was cut to 1 MiB']);
  });

  it('drops Content-Encoding from a decoded body', () => {
    const r = fromCapturedRequest(captured({ sizeBytes: 30, text: 'plain', decodedFrom: 'gzip' }));
    expect(r.headers).toEqual([]);
    expect(fromCapturedRequest(captured({})).headers.length).toBe(1);
  });
});
