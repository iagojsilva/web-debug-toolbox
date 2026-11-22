// Turns a request captured by the proxy into Request Repeater inputs (the same shape as a cURL
// import). Pure, no Angular imports. Tests: send-to-repeater.spec.ts.
import { CurlImport } from '../request-repeater/curl-import';
import { HTTP_METHODS, HttpMethod, methodHasBody } from '../request-repeater/request-repeater.models';
import { CapturedRequest } from './proxy.models';

/** Connection-level headers, and ones the repeater's HTTP client computes itself. */
const DROPPED = new Set([
  'connection',
  'keep-alive',
  'proxy-connection',
  'proxy-authorization',
  'te',
  'trailer',
  'transfer-encoding',
  'upgrade',
  'content-length',
]);

export function toRepeaterImport(request: CapturedRequest): CurlImport {
  const warnings: string[] = [];
  const body = request.body;
  const hasBody = body.sizeBytes > 0;

  let method: HttpMethod;
  if ((HTTP_METHODS as readonly string[]).includes(request.method)) {
    method = request.method as HttpMethod;
  } else {
    method = hasBody ? 'POST' : 'GET';
    warnings.push(`The ${request.method} method is not supported by the repeater and was replaced by ${method}`);
  }

  let text: string | null = null;
  if (hasBody) {
    if (!methodHasBody(method)) {
      warnings.push('The request body was dropped: GET requests are sent without a body');
    } else if (body.isBinary || body.text === null) {
      warnings.push(
        body.decodeError
          ? `The request body was dropped: ${body.decodeError}`
          : 'The request body was dropped: it is binary',
      );
    } else {
      text = body.text;
      if (body.truncated) warnings.push('The request body was cut to 1 MiB');
    }
  }

  let authority: string | null = null;
  try {
    authority = new URL(request.url).host.toLowerCase();
  } catch {
    authority = null;
  }

  const headers = request.headers.filter((h) => {
    const name = h.name.toLowerCase();
    if (DROPPED.has(name)) return false;
    // Same as the URL: the client sets it anyway.
    if (name === 'host') return h.value.trim().toLowerCase() !== authority;
    if (name === 'accept-encoding') {
      warnings.push('Accept-Encoding was dropped so the repeater can decompress responses itself');
      return false;
    }
    // The body was decoded for display, so it is no longer encoded.
    if (name === 'content-encoding' && text !== null && body.decodedFrom) {
      warnings.push(`The ${body.decodedFrom}-encoded body is sent decoded (Content-Encoding dropped)`);
      return false;
    }
    return true;
  });

  return { url: request.url, method, body: text, headers: headers.map((h) => ({ ...h })), options: {}, warnings };
}
