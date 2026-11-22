// A request captured by the proxy, as a Swapper slot. Pure. Tests: from-proxy.spec.ts.
import { CapturedRequest } from '../proxy/proxy.models';
import { SwapRequest } from './swapper.models';

export function fromCapturedRequest(r: CapturedRequest): SwapRequest {
  const b = r.body;
  let body: string | null = null;
  let bodyNote: string | null = null;
  if (b.sizeBytes > 0) {
    if (b.isBinary || b.text === null) {
      bodyNote = b.decodeError ?? 'The body is binary and was not kept';
    } else {
      body = b.text;
      if (b.truncated) bodyNote = 'The body was cut to 1 MiB';
    }
  }
  // The text is decoded: drop the Content-Encoding it no longer has.
  const headers = r.headers
    .filter((h) => !(body !== null && b.decodedFrom && h.name.toLowerCase() === 'content-encoding'))
    .map((h) => ({ ...h }));
  return { method: r.method, url: r.url, headers, body, bodyNote };
}
