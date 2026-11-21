// Parse a `curl` command line (bash syntax, e.g. Burp's "Copy as curl command") into Request
// Repeater inputs. Pure functions, no Angular imports. Tests: curl-import.spec.ts.
import { HeaderPair, HttpMethod, PLACEHOLDER, RepeaterFormOptions } from './request-repeater.models';

export interface CurlImport {
  /** The request URL, used as the new URL template. */
  url: string;
  /** GET, or POST when the command sends a body or asks for POST. */
  method: HttpMethod;
  /** Request body (POST only), or null. */
  body: string | null;
  /** Headers to send, in command order (cookies merged into one `Cookie` header). */
  headers: HeaderPair[];
  /** Options the command sets. Options it doesn't mention are left out. */
  options: Partial<RepeaterFormOptions>;
  /** Parts of the command that could not be imported, in plain words. */
  warnings: string[];
}

export class CurlParseError extends Error {}

// ---------------------------------------------------------------------------
// Shell tokenizer
// ---------------------------------------------------------------------------

const ANSI_C_SIMPLE: Record<string, string> = {
  a: '\x07',
  b: '\b',
  e: '\x1b',
  E: '\x1b',
  f: '\f',
  n: '\n',
  r: '\r',
  t: '\t',
  v: '\v',
  '\\': '\\',
  "'": "'",
  '"': '"',
  '?': '?',
};

/**
 * Splits a command line into words the way bash would for the quoting curl exporters use:
 * `'single'`, `"double"`, `$'ANSI-C'`, backslash escapes and backslash-newline continuations.
 * Variables, globs and command substitution are not expanded.
 */
export function tokenizeShell(input: string): string[] {
  const s = input.replace(/\r\n?/g, '\n');
  const words: string[] = [];
  let word = '';
  let inWord = false;
  let i = 0;

  const fail = (msg: string): never => {
    throw new CurlParseError(msg);
  };

  while (i < s.length) {
    const c = s[i];

    if (c === ' ' || c === '\t' || c === '\n') {
      if (inWord) {
        words.push(word);
        word = '';
        inWord = false;
      }
      i++;
      continue;
    }

    if (c === '\\') {
      if (s[i + 1] === '\n') {
        i += 2; // line continuation
        continue;
      }
      if (i + 1 >= s.length) fail('Command ends with a lone backslash');
      word += s[i + 1];
      inWord = true;
      i += 2;
      continue;
    }

    if (c === "'") {
      const end = s.indexOf("'", i + 1);
      if (end < 0) fail('Unterminated single quote');
      word += s.slice(i + 1, end);
      inWord = true;
      i = end + 1;
      continue;
    }

    if (c === '$' && s[i + 1] === "'") {
      i += 2;
      let closed = false;
      while (i < s.length) {
        const d = s[i];
        if (d === "'") {
          closed = true;
          i++;
          break;
        }
        if (d !== '\\') {
          word += d;
          i++;
          continue;
        }
        const e = s[i + 1];
        if (e === undefined) break;
        if (e in ANSI_C_SIMPLE) {
          word += ANSI_C_SIMPLE[e];
          i += 2;
        } else if (e === 'x') {
          const m = /^[0-9a-fA-F]{1,2}/.exec(s.slice(i + 2));
          if (m) {
            word += String.fromCharCode(parseInt(m[0], 16));
            i += 2 + m[0].length;
          } else {
            word += '\\x';
            i += 2;
          }
        } else if (e === 'u' || e === 'U') {
          const m = (e === 'u' ? /^[0-9a-fA-F]{1,4}/ : /^[0-9a-fA-F]{1,8}/).exec(s.slice(i + 2));
          if (m) {
            word += String.fromCodePoint(parseInt(m[0], 16));
            i += 2 + m[0].length;
          } else {
            word += '\\' + e;
            i += 2;
          }
        } else if (/[0-7]/.test(e)) {
          const m = /^[0-7]{1,3}/.exec(s.slice(i + 1))!;
          word += String.fromCharCode(parseInt(m[0], 8) & 0xff);
          i += 1 + m[0].length;
        } else {
          word += '\\' + e; // unknown escape: bash keeps it as-is
          i += 2;
        }
      }
      if (!closed) fail("Unterminated $'...' quote");
      inWord = true;
      continue;
    }

    if (c === '"') {
      i++;
      let closed = false;
      while (i < s.length) {
        const d = s[i];
        if (d === '"') {
          closed = true;
          i++;
          break;
        }
        if (d === '\\' && i + 1 < s.length && '"\\$`\n'.includes(s[i + 1])) {
          if (s[i + 1] !== '\n') word += s[i + 1];
          i += 2;
          continue;
        }
        word += d;
        i++;
      }
      if (!closed) fail('Unterminated double quote');
      inWord = true;
      continue;
    }

    word += c;
    inWord = true;
    i++;
  }

  if (inWord) words.push(word);
  return words;
}

// ---------------------------------------------------------------------------
// curl option parsing
// ---------------------------------------------------------------------------

/** Long option names for the short flags we understand. */
const SHORT_TO_LONG: Record<string, string> = {
  X: '--request',
  H: '--header',
  b: '--cookie',
  A: '--user-agent',
  e: '--referer',
  u: '--user',
  m: '--max-time',
  d: '--data',
  F: '--form',
  T: '--upload-file',
  x: '--proxy',
  o: '--output',
  w: '--write-out',
  c: '--cookie-jar',
  E: '--cert',
  K: '--config',
  r: '--range',
  z: '--time-cond',
  Y: '--speed-limit',
  y: '--speed-time',
  C: '--continue-at',
  D: '--dump-header',
  k: '--insecure',
  L: '--location',
  G: '--get',
  I: '--head',
  i: '--include',
  s: '--silent',
  S: '--show-error',
  v: '--verbose',
  g: '--globoff',
  f: '--fail',
  O: '--remote-name',
  N: '--no-buffer',
  '#': '--progress-bar',
  '0': '--http1.0',
  '1': '--tlsv1',
  '4': '--ipv4',
  '6': '--ipv6',
};

/** Options that take a value (the next word). */
const TAKES_VALUE = new Set([
  '--request',
  '--header',
  '--cookie',
  '--user-agent',
  '--referer',
  '--user',
  '--max-time',
  '--connect-timeout',
  '--data',
  '--data-raw',
  '--data-ascii',
  '--data-binary',
  '--data-urlencode',
  '--json',
  '--form',
  '--form-string',
  '--upload-file',
  '--proxy',
  '--proxy-user',
  '--output',
  '--write-out',
  '--cookie-jar',
  '--cert',
  '--key',
  '--cacert',
  '--capath',
  '--config',
  '--range',
  '--time-cond',
  '--speed-limit',
  '--speed-time',
  '--continue-at',
  '--dump-header',
  '--url',
  '--max-redirs',
  '--resolve',
  '--connect-to',
  '--interface',
  '--retry',
  '--retry-delay',
  '--retry-max-time',
  '--limit-rate',
  '--oauth2-bearer',
  '--aws-sigv4',
  '--trace',
  '--trace-ascii',
  '--stderr',
  '--unix-socket',
  '--abstract-unix-socket',
  '--ciphers',
  '--tls-max',
  '--variable',
  '--expand-url',
]);

/** Flags that change nothing for the Request Repeater; ignored without a warning. */
const NO_EFFECT_FLAGS = new Set([
  '--include',
  '--silent',
  '--show-error',
  '--verbose',
  '--globoff',
  '--compressed',
  '--fail',
  '--no-buffer',
  '--progress-bar',
  '--http1.0',
  '--http1.1',
  '--http2',
  '--http2-prior-knowledge',
  '--http3',
  '--tlsv1',
  '--tlsv1.0',
  '--tlsv1.1',
  '--tlsv1.2',
  '--tlsv1.3',
  '--ipv4',
  '--ipv6',
  '--path-as-is',
  '--no-progress-meter',
  '--remote-name',
]);

/** Headers that the HTTP client must manage itself. */
const DROPPED_HEADERS = new Set(['content-length', 'connection', 'transfer-encoding', 'keep-alive']);

/** Options whose value becomes (part of) the request body, joined with `&` like curl does. */
const DATA_OPTIONS = new Set(['--data', '--data-raw', '--data-ascii', '--data-binary', '--data-urlencode', '--json']);

/** Body options that can't be imported (multipart forms, file uploads). */
const UNSUPPORTED_BODY_OPTIONS = new Set(['--form', '--form-string', '--upload-file']);

/** curl's `--data-urlencode` encoding: everything except unreserved characters. */
function curlUrlEncode(text: string): string {
  return encodeURIComponent(text).replace(/[!'()*]/g, (c) => '%' + c.charCodeAt(0).toString(16).toUpperCase());
}

/**
 * One `--data*` value as curl would send it, or null (with a warning) when it reads a file.
 * `--data-raw` and `--json` never read files; the others do with a leading `@`.
 */
function dataPart(opt: string, value: string, warnings: string[]): string | null {
  if (opt === '--data-urlencode') {
    // Forms: "content", "=content", "name=content", "@file", "name@file".
    const eq = value.indexOf('=');
    const at = value.indexOf('@');
    if (at >= 0 && (eq < 0 || at < eq)) {
      warnings.push(`Body file in --data-urlencode "${value}" was ignored`);
      return null;
    }
    if (eq < 0) return curlUrlEncode(value);
    const name = value.slice(0, eq);
    return (name === '' ? '' : name + '=') + curlUrlEncode(value.slice(eq + 1));
  }
  if (opt !== '--data-raw' && opt !== '--json' && value.startsWith('@')) {
    warnings.push(`Body file ${value} was ignored (only inline data is imported)`);
    return null;
  }
  return value;
}

function base64Utf8(text: string): string {
  let bin = '';
  for (const byte of new TextEncoder().encode(text)) bin += String.fromCharCode(byte);
  return btoa(bin);
}

/** `host` or `host:port` of a URL, with default ports left out, for comparing with a Host header. */
function urlAuthority(url: string): string | null {
  try {
    return new URL(url.split(PLACEHOLDER).join('x')).host.toLowerCase();
  } catch {
    return null;
  }
}

/**
 * Parses a `curl` command into Request Repeater inputs. Throws `CurlParseError` when the text is
 * not a curl command or has no URL. Anything that can't be represented (methods other than GET and
 * POST, multipart forms, files…) is skipped and reported in `warnings`.
 */
export function parseCurl(command: string): CurlImport {
  const words = tokenizeShell(command.trim());
  if (words.length === 0) {
    throw new CurlParseError('Paste a curl command');
  }
  if (!/(^|\/)curl(\.exe)?$/.test(words[0])) {
    throw new CurlParseError('The command must start with "curl"');
  }

  const headers: HeaderPair[] = [];
  const cookies: string[] = [];
  const urls: string[] = [];
  const data: string[] = [];
  let json = false;
  const options: Partial<RepeaterFormOptions> = {};
  const warnings: string[] = [];
  let method: string | null = null;
  let getFlag = false;
  let pathAsIs = false;
  let followRedirects = false;
  let endOfOptions = false;

  const needValue = (opt: string, value: string | undefined): string => {
    if (value === undefined) throw new CurlParseError(`Option ${opt} needs a value`);
    return value;
  };

  const handle = (opt: string, value: string | undefined): void => {
    switch (opt) {
      case '--request':
        method = needValue(opt, value).toUpperCase();
        break;
      case '--header': {
        const raw = needValue(opt, value);
        if (raw.startsWith('@')) {
          warnings.push(`Header file ${raw} was ignored`);
          break;
        }
        const semi = /^([^:;\s]+);$/.exec(raw); // `Name;` = header with an empty value
        if (semi) {
          headers.push({ name: semi[1], value: '' });
          break;
        }
        const colon = raw.indexOf(':');
        if (colon <= 0) {
          warnings.push(`Header "${raw}" is not in "Name: value" form and was ignored`);
          break;
        }
        const name = raw.slice(0, colon).trim();
        const val = raw.slice(colon + 1).trim();
        if (val === '') {
          warnings.push(`Header "${name}:" removes a header in curl and was ignored`);
          break;
        }
        headers.push({ name, value: val });
        break;
      }
      case '--cookie': {
        const c = needValue(opt, value);
        if (c.includes('=')) cookies.push(c.trim());
        else warnings.push(`Cookie file "${c}" was ignored (only inline cookies are imported)`);
        break;
      }
      case '--user-agent':
        headers.push({ name: 'User-Agent', value: needValue(opt, value) });
        break;
      case '--referer': {
        const r = needValue(opt, value).replace(/;auto$/, '');
        if (r !== '') headers.push({ name: 'Referer', value: r });
        break;
      }
      case '--user': {
        const u = needValue(opt, value);
        headers.push({ name: 'Authorization', value: 'Basic ' + base64Utf8(u.includes(':') ? u : u + ':') });
        break;
      }
      case '--oauth2-bearer':
        headers.push({ name: 'Authorization', value: 'Bearer ' + needValue(opt, value) });
        break;
      case '--max-time': {
        const secs = Number(needValue(opt, value));
        if (Number.isFinite(secs) && secs > 0) {
          options.timeoutSecs = Math.min(300, Math.max(1, Math.ceil(secs)));
        } else {
          warnings.push(`--max-time "${value}" is not a number and was ignored`);
        }
        break;
      }
      case '--insecure':
        options.acceptInvalidCerts = true;
        break;
      case '--location':
      case '--location-trusted':
        followRedirects = true;
        break;
      case '--get':
        getFlag = true;
        break;
      case '--head':
        method = 'HEAD';
        break;
      case '--path-as-is':
        pathAsIs = true;
        break;
      case '--url':
        urls.push(needValue(opt, value));
        break;
      case '--proxy':
        warnings.push('The --proxy option was ignored; set a proxy in Settings instead');
        break;
      default:
        if (DATA_OPTIONS.has(opt)) {
          const part = dataPart(opt, needValue(opt, value), warnings);
          if (part !== null) data.push(part);
          if (opt === '--json') json = true;
        } else if (UNSUPPORTED_BODY_OPTIONS.has(opt)) {
          needValue(opt, value);
          warnings.push(`${opt} (multipart form or file upload) is not supported and was ignored`);
        } else if (!NO_EFFECT_FLAGS.has(opt)) {
          warnings.push(`Option ${opt} is not supported and was ignored`);
        }
    }
  };

  for (let i = 1; i < words.length; i++) {
    const w = words[i];

    if (endOfOptions || !w.startsWith('-') || w === '-') {
      urls.push(w);
      continue;
    }
    if (w === '--') {
      endOfOptions = true;
      continue;
    }

    if (w.startsWith('--')) {
      // `--no-foo` turns a boolean flag off; only matters for the ones we act on.
      if (w === '--no-location' || w === '--no-insecure') continue;
      if (TAKES_VALUE.has(w)) {
        handle(w, words[++i]);
      } else {
        handle(w, undefined);
      }
      continue;
    }

    // Short options: `-k`, `-sSk` (bundled flags), `-HName: v` (attached value), `-H value`.
    for (let j = 1; j < w.length; j++) {
      const letter = w[j];
      const long = SHORT_TO_LONG[letter];
      if (!long) {
        warnings.push(`Option -${letter} is not supported and was ignored`);
        continue;
      }
      if (TAKES_VALUE.has(long)) {
        const attached = w.slice(j + 1);
        handle(long, attached !== '' ? attached : words[++i]);
        break;
      }
      handle(long, undefined);
    }
  }

  if (urls.length === 0) {
    throw new CurlParseError('No URL found in the curl command');
  }
  let url = urls[0];
  if (urls.length > 1) {
    warnings.push(`Only the first URL is used; ${urls.length - 1} more ignored`);
  }
  if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(url)) {
    url = 'http://' + url; // curl's default scheme
  }
  if (!/^https?:\/\//i.test(url)) {
    throw new CurlParseError('Only http:// and https:// URLs are supported');
  }

  // Body data: with -G curl moves it to the query string; otherwise it's a request body (POST).
  let body: string | null = null;
  if (data.length > 0) {
    if (getFlag) {
      const query = data.join('&');
      const hashAt = url.indexOf('#');
      const base = hashAt >= 0 ? url.slice(0, hashAt) : url;
      url = base + (base.includes('?') ? '&' : '?') + query;
    } else {
      body = data.join('&');
    }
  }

  // curl sends POST when there is a body, unless -X says otherwise.
  let finalMethod: HttpMethod = body !== null ? 'POST' : 'GET';
  if (getFlag && method === null) finalMethod = 'GET';
  if (method === 'GET' || method === 'POST') {
    finalMethod = method;
  } else if (method !== null) {
    warnings.push(`The ${method} method is not supported and was replaced by ${finalMethod}`);
  }
  if (finalMethod === 'GET' && body !== null) {
    warnings.push('The request body was ignored: GET requests are sent without a body');
    body = null;
  }

  // --json implies these headers unless the command sets them.
  if (json) {
    const has = (n: string) => headers.some((h) => h.name.toLowerCase() === n);
    if (!has('content-type')) headers.push({ name: 'Content-Type', value: 'application/json' });
    if (!has('accept')) headers.push({ name: 'Accept', value: 'application/json' });
  }

  if (cookies.length > 0) {
    headers.push({ name: 'Cookie', value: cookies.join('; ') });
  }

  // A Host header that just repeats the URL's host adds nothing; the client sets it anyway.
  const authority = urlAuthority(url);
  const finalHeaders = headers.filter((h) => {
    const lower = h.name.toLowerCase();
    if (DROPPED_HEADERS.has(lower)) {
      warnings.push(`The ${h.name} header was dropped: the HTTP client sets it`);
      return false;
    }
    if (lower === 'host' && authority !== null) {
      return h.value.trim().toLowerCase() !== authority;
    }
    return true;
  });

  // curl only follows redirects with -L, so mirror that.
  options.followRedirects = followRedirects;

  if (pathAsIs) {
    const path = url.replace(/^https?:\/\/[^/?#]*/i, '').split(/[?#]/)[0];
    if (path.split('/').some((seg) => seg === '.' || seg === '..')) {
      warnings.push('The URL path has "." or ".." segments, which will be normalized (--path-as-is is not supported)');
    }
  }

  if (!url.includes(PLACEHOLDER) && !(body ?? '').includes(PLACEHOLDER)) {
    warnings.push(
      finalMethod === 'POST'
        ? `Put ${PLACEHOLDER} in the URL or the body where each value should go`
        : `Put ${PLACEHOLDER} in the URL where each value should go`,
    );
  }

  return { url, method: finalMethod, body, headers: finalHeaders, options, warnings };
}
