import { CurlParseError, parseCurl, tokenizeShell } from './curl-import';

const BURP_EXAMPLE = String.raw`curl --path-as-is -i -s -k -X $'GET' \
    -H $'Host: 0ad9000103b82b6a80806c6600450079.web-security-academy.net' -H $'User-Agent: Mozilla/5.0 (X11; Ubuntu; Linux x86_64; rv:159.0) Gecko/20100101 Firefox/159.0' -H $'Accept: text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8' -H $'Accept-Language: en-US,en;q=0.9' -H $'Accept-Encoding: gzip, deflate, br' -H $'Upgrade-Insecure-Requests: 1' -H $'Sec-Fetch-Dest: document' -H $'Sec-Fetch-Mode: navigate' -H $'Sec-Fetch-Site: none' -H $'Sec-Fetch-User: ?1' -H $'Priority: u=0, i' -H $'Te: trailers' \
    -b $'session=j0MlLx5Rcnr8GnjSK4rPY88qR3UOZnRy' \
    $'https://0ad9000103b82b6a80806c6600450079.web-security-academy.net/my-account%2f%2e%2e%2fresources'`;

function header(result: ReturnType<typeof parseCurl>, name: string): string | undefined {
  return result.headers.find((h) => h.name.toLowerCase() === name.toLowerCase())?.value;
}

describe('tokenizeShell', () => {
  it('splits on whitespace and joins backslash-newline continuations', () => {
    expect(tokenizeShell('curl -k \\\n  http://a')).toEqual(['curl', '-k', 'http://a']);
    expect(tokenizeShell('curl -k \\\r\n  http://a')).toEqual(['curl', '-k', 'http://a']);
  });

  it('handles single, double and adjacent quotes', () => {
    expect(tokenizeShell(`a 'b c' "d e" f'g'"h"`)).toEqual(['a', 'b c', 'd e', 'fgh']);
    expect(tokenizeShell(`"a \\"q\\" \\\\ \\$x \\n"`)).toEqual(['a "q" \\ $x \\n']);
    expect(tokenizeShell(`'it'\\''s'`)).toEqual(["it's"]);
  });

  it("decodes $'...' ANSI-C escapes", () => {
    expect(tokenizeShell(`$'a\\'b' $'\\x41\\u00e9\\101\\t\\n\\\\'`)).toEqual(["a'b", 'AéA\t\n\\']);
  });

  it('keeps an empty quoted word', () => {
    expect(tokenizeShell(`a '' b`)).toEqual(['a', '', 'b']);
  });

  it('rejects unterminated quotes', () => {
    expect(() => tokenizeShell(`a 'b`)).toThrowError(CurlParseError);
    expect(() => tokenizeShell(`a "b`)).toThrowError(CurlParseError);
    expect(() => tokenizeShell(`a $'b`)).toThrowError(CurlParseError);
  });
});

describe('parseCurl', () => {
  it('imports the Burp Suite "Copy as curl command" example', () => {
    const r = parseCurl(BURP_EXAMPLE);
    expect(r.url).toBe(
      'https://0ad9000103b82b6a80806c6600450079.web-security-academy.net/my-account%2f%2e%2e%2fresources',
    );
    expect(r.options).toEqual({ acceptInvalidCerts: true, followRedirects: false });
    // Host matches the URL, so it is dropped; everything else is kept in order, cookie last.
    expect(r.headers.map((h) => h.name)).toEqual([
      'User-Agent',
      'Accept',
      'Accept-Language',
      'Accept-Encoding',
      'Upgrade-Insecure-Requests',
      'Sec-Fetch-Dest',
      'Sec-Fetch-Mode',
      'Sec-Fetch-Site',
      'Sec-Fetch-User',
      'Priority',
      'Te',
      'Cookie',
    ]);
    expect(header(r, 'User-Agent')).toBe(
      'Mozilla/5.0 (X11; Ubuntu; Linux x86_64; rv:159.0) Gecko/20100101 Firefox/159.0',
    );
    expect(header(r, 'Priority')).toBe('u=0, i');
    expect(header(r, 'Cookie')).toBe('session=j0MlLx5Rcnr8GnjSK4rPY88qR3UOZnRy');
    // GET, -i, -s and --path-as-is (no dot segments) are fine; a missing [PLACEHOLDER] is fine too.
    expect(r.warnings).toEqual([]);
  });

  it('keeps [PLACEHOLDER] in the URL', () => {
    const r = parseCurl(`curl 'https://x.test/a/[PLACEHOLDER]?q=1'`);
    expect(r.url).toBe('https://x.test/a/[PLACEHOLDER]?q=1');
    expect(r.warnings).toEqual([]);
  });

  it('sets followRedirects only with -L', () => {
    expect(parseCurl('curl -L https://x.test/[PLACEHOLDER]').options.followRedirects).toBeTrue();
    expect(parseCurl('curl --location https://x.test/[PLACEHOLDER]').options.followRedirects).toBeTrue();
    expect(parseCurl('curl https://x.test/[PLACEHOLDER]').options.followRedirects).toBeFalse();
  });

  it('expands bundled short flags and attached values', () => {
    const r = parseCurl(`curl -sSLk -HX-A:1 -H 'X-B: 2' https://x.test/[PLACEHOLDER]`);
    expect(r.options).toEqual({ acceptInvalidCerts: true, followRedirects: true });
    expect(r.headers).toEqual([
      { name: 'X-A', value: '1' },
      { name: 'X-B', value: '2' },
    ]);
  });

  it('merges cookies and maps -A, -e, -u and --oauth2-bearer to headers', () => {
    const r = parseCurl(
      `curl -b 'a=1' --cookie 'b=2; c=3' -A 'UA/1' -e 'https://ref.test/' -u 'user:päss' https://x.test/[PLACEHOLDER]`,
    );
    expect(header(r, 'Cookie')).toBe('a=1; b=2; c=3');
    expect(header(r, 'User-Agent')).toBe('UA/1');
    expect(header(r, 'Referer')).toBe('https://ref.test/');
    expect(header(r, 'Authorization')).toBe('Basic dXNlcjpww6Rzcw==');
    expect(header(parseCurl('curl --oauth2-bearer tok https://x.test/'), 'Authorization')).toBe('Bearer tok');
  });

  it('warns about a cookie file instead of importing it', () => {
    const r = parseCurl('curl -b cookies.txt https://x.test/[PLACEHOLDER]');
    expect(header(r, 'Cookie')).toBeUndefined();
    expect(r.warnings[0]).toContain('cookies.txt');
  });

  it('maps --max-time to a timeout in range', () => {
    expect(parseCurl('curl -m 2.5 https://x.test/').options.timeoutSecs).toBe(3);
    expect(parseCurl('curl --max-time 9999 https://x.test/').options.timeoutSecs).toBe(300);
    expect(parseCurl('curl --max-time 0.1 https://x.test/').options.timeoutSecs).toBe(1);
    expect(parseCurl('curl --max-time abc https://x.test/').options.timeoutSecs).toBeUndefined();
  });

  it('imports POST requests with their body', () => {
    const post = parseCurl(`curl -X POST -d 'a=1' -d 'b=[PLACEHOLDER]' https://x.test/login`);
    expect(post.method).toBe('POST');
    expect(post.body).toBe('a=1&b=[PLACEHOLDER]');
    expect(post.warnings).toEqual([]);

    const implicit = parseCurl(`curl --data-raw '@not-a-file' https://x.test/[PLACEHOLDER]`);
    expect(implicit.method).toBe('POST');
    expect(implicit.body).toBe('@not-a-file');

    const noBody = parseCurl(`curl -X POST https://x.test/[PLACEHOLDER]`);
    expect(noBody.method).toBe('POST');
    expect(noBody.body).toBeNull();
  });

  it('imports a Burp POST request', () => {
    const r = parseCurl(String.raw`curl -i -s -k -X $'POST' \
    -H $'Host: x.test' -H $'Content-Type: application/x-www-form-urlencoded' -H $'Content-Length: 29' \
    --data-binary $'username=admin&password=[PLACEHOLDER]' \
    $'https://x.test/login'`);
    expect(r.method).toBe('POST');
    expect(r.body).toBe('username=admin&password=[PLACEHOLDER]');
    expect(r.headers).toEqual([{ name: 'Content-Type', value: 'application/x-www-form-urlencoded' }]);
    expect(r.warnings).toEqual(['The Content-Length header was dropped: the HTTP client sets it']);
  });

  it('encodes --data-urlencode like curl', () => {
    const r = parseCurl(`curl --data-urlencode 'q=a b&c' --data-urlencode '=x/y' --data-urlencode 'plain!' https://x.test/[PLACEHOLDER]`);
    expect(r.body).toBe('q=a%20b%26c&x%2Fy&plain%21');
  });

  it('sets JSON headers for --json unless given', () => {
    const r = parseCurl(`curl --json '{"a":"[PLACEHOLDER]"}' https://x.test/api`);
    expect(r.method).toBe('POST');
    expect(r.body).toBe('{"a":"[PLACEHOLDER]"}');
    expect(r.headers).toEqual([
      { name: 'Content-Type', value: 'application/json' },
      { name: 'Accept', value: 'application/json' },
    ]);
    expect(r.warnings).toEqual([]);

    const own = parseCurl(`curl -H 'Accept: */*' --json '{}' https://x.test/[PLACEHOLDER]`);
    expect(own.headers.map((h) => h.name)).toEqual(['Accept', 'Content-Type']);
  });

  it('imports DELETE requests, with or without a body', () => {
    const del = parseCurl(`curl -X DELETE https://x.test/items/[PLACEHOLDER]`);
    expect(del.method).toBe('DELETE');
    expect(del.body).toBeNull();
    expect(del.warnings).toEqual([]);

    const withBody = parseCurl(`curl -X delete -d 'force=1' https://x.test/items/[PLACEHOLDER]`);
    expect(withBody.method).toBe('DELETE');
    expect(withBody.body).toBe('force=1');
  });

  it('warns about file bodies, multipart forms and other methods', () => {
    const file = parseCurl(`curl -d @body.txt https://x.test/[PLACEHOLDER]`);
    expect(file.body).toBeNull();
    expect(file.warnings.some((w) => w.includes('body.txt'))).toBeTrue();

    const form = parseCurl(`curl -F 'f=@x.png' https://x.test/[PLACEHOLDER]`);
    expect(form.warnings.some((w) => w.includes('multipart'))).toBeTrue();

    const trace = parseCurl(`curl -X TRACE -d 'a=1' https://x.test/[PLACEHOLDER]`);
    expect(trace.method).toBe('POST');
    expect(trace.warnings.some((w) => w.includes('TRACE'))).toBeTrue();

    const getWithBody = parseCurl(`curl -X GET -d 'a=1' https://x.test/[PLACEHOLDER]`);
    expect(getWithBody.method).toBe('GET');
    expect(getWithBody.body).toBeNull();
    expect(getWithBody.warnings.some((w) => w.includes('body was ignored'))).toBeTrue();

  });

  it('imports PUT, PATCH, HEAD and OPTIONS', () => {
    const put = parseCurl(`curl -X PUT -d 'a=1' https://x.test/items/[PLACEHOLDER]`);
    expect([put.method, put.body, put.warnings]).toEqual(['PUT', 'a=1', []]);
    const patch = parseCurl(`curl --request patch --json '{"a":1}' https://x.test/items/1`);
    expect([patch.method, patch.body]).toEqual(['PATCH', '{"a":1}']);

    const head = parseCurl(`curl -I https://x.test/[PLACEHOLDER]`);
    expect([head.method, head.warnings]).toEqual(['HEAD', []]);

    const options = parseCurl(`curl -X OPTIONS -d 'x' https://x.test/`);
    expect(options.method).toBe('OPTIONS');
    expect(options.body).toBeNull();
    expect(options.warnings).toContain('The request body was ignored: OPTIONS requests are sent without a body');
  });

  it('imports requests without a placeholder with no warning', () => {
    expect(parseCurl(`curl -d 'a=1' https://x.test/`).warnings).toEqual([]);
    expect(parseCurl(`curl https://x.test/`).warnings).toEqual([]);
  });

  it('moves data into the query string with -G', () => {
    const r = parseCurl(`curl -G -d 'a=1' --data 'b=[PLACEHOLDER]' 'https://x.test/p?z=0'`);
    expect(r.url).toBe('https://x.test/p?z=0&a=1&b=[PLACEHOLDER]');
    expect(r.method).toBe('GET');
    expect(r.body).toBeNull();
    expect(r.warnings).toEqual([]);
  });

  it('keeps a Host header that differs from the URL host', () => {
    const r = parseCurl(`curl -H 'Host: other.test' -H 'Host: x.test' https://x.test/[PLACEHOLDER]`);
    expect(r.headers).toEqual([{ name: 'Host', value: 'other.test' }]);
  });

  it('drops headers the HTTP client manages', () => {
    const r = parseCurl(`curl -H 'Content-Length: 0' -H 'Connection: close' https://x.test/[PLACEHOLDER]`);
    expect(r.headers).toEqual([]);
    expect(r.warnings.length).toBe(2);
  });

  it('handles header edge cases', () => {
    const r = parseCurl(`curl -H 'X-Empty;' -H 'X-Remove:' -H 'nocolon' -H @file.txt https://x.test/[PLACEHOLDER]`);
    expect(r.headers).toEqual([{ name: 'X-Empty', value: '' }]);
    expect(r.warnings.length).toBe(3);
  });

  it('adds http:// when the URL has no scheme, and accepts --url', () => {
    expect(parseCurl('curl x.test/[PLACEHOLDER]').url).toBe('http://x.test/[PLACEHOLDER]');
    expect(parseCurl('curl --url https://x.test/[PLACEHOLDER]').url).toBe('https://x.test/[PLACEHOLDER]');
  });

  it('uses the first of several URLs and warns', () => {
    const r = parseCurl('curl https://a.test/[PLACEHOLDER] https://b.test/');
    expect(r.url).toBe('https://a.test/[PLACEHOLDER]');
    expect(r.warnings.length).toBe(1);
  });

  it('warns about literal dot segments with --path-as-is', () => {
    const r = parseCurl('curl --path-as-is https://x.test/a/../[PLACEHOLDER]');
    expect(r.warnings.some((w) => w.includes('--path-as-is'))).toBeTrue();
  });

  it('warns about unknown options and --proxy', () => {
    const r = parseCurl('curl --frobnicate -Q -x http://127.0.0.1:8080 https://x.test/[PLACEHOLDER]');
    expect(r.url).toBe('https://x.test/[PLACEHOLDER]');
    expect(r.warnings.length).toBe(3);
  });

  it('rejects input that is not a usable curl command', () => {
    expect(() => parseCurl('')).toThrowError(CurlParseError, 'Paste a curl command');
    expect(() => parseCurl('wget https://x.test/')).toThrowError(CurlParseError);
    expect(() => parseCurl('curl -k')).toThrowError(CurlParseError, 'No URL found in the curl command');
    expect(() => parseCurl('curl -H')).toThrowError(CurlParseError);
    expect(() => parseCurl('curl ftp://x.test/')).toThrowError(CurlParseError);
  });

  it('accepts a full path to curl', () => {
    expect(parseCurl('/usr/bin/curl https://x.test/').url).toBe('https://x.test/');
  });
});
