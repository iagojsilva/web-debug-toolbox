import { hostMatches, hostnameOf, inScope, normalizeScopePattern, subdomainPattern } from './proxy-scope';

describe('proxy scope', () => {
  it('normalizes hosts, URLs and ports like the backend', () => {
    expect(normalizeScopePattern(' Example.COM ')).toBe('example.com');
    expect(normalizeScopePattern('https://api.example.com/v1?x=1')).toBe('api.example.com');
    expect(normalizeScopePattern('example.com:8443')).toBe('example.com');
    expect(normalizeScopePattern('*.example.com')).toBe('*.example.com');
    expect(normalizeScopePattern('[::1]:8080')).toBe('[::1]');
  });

  it('rejects empty or odd patterns', () => {
    for (const bad of ['', '  ', '*', '*.*', 'exa mple.com', 'https://', 'a b/c']) {
      expect(normalizeScopePattern(bad)).withContext(bad).toBeNull();
    }
  });

  it('matches globs', () => {
    expect(hostMatches('example.com', 'example.com')).toBeTrue();
    expect(hostMatches('example.com', 'api.example.com')).toBeFalse();
    expect(hostMatches('example.com', 'exampleXcom')).toBeFalse(); // dots are literal
    expect(hostMatches('*.example.com', 'a.b.example.com')).toBeTrue();
    expect(hostMatches('*.example.com', 'example.com')).toBeFalse();
    expect(hostMatches('api*.test', 'api-v2.test')).toBeTrue();
    expect(hostMatches('127.0.0.*', '127.0.0.1')).toBeTrue();
    expect(hostMatches('[::1]', '[::1]')).toBeTrue();
  });

  it('records everything with an empty scope', () => {
    expect(inScope([], 'x.test')).toBeTrue();
    expect(inScope(['a.test', '*.b.test'], 'y.b.test')).toBeTrue();
    expect(inScope(['a.test'], 'c.test')).toBeFalse();
  });

  it('extracts host names and suggests subdomain patterns', () => {
    expect(hostnameOf('https://API.example.com:8443/x')).toBe('api.example.com');
    expect(hostnameOf('http://[::1]:8080/')).toBe('[::1]');
    expect(hostnameOf('junk')).toBe('');
    expect(subdomainPattern('api.example.com')).toBe('*.example.com');
    expect(subdomainPattern('example.com')).toBe('*.example.com');
    expect(subdomainPattern('localhost')).toBeNull();
    expect(subdomainPattern('10.0.0.1')).toBeNull();
    expect(subdomainPattern('[::1]')).toBeNull();
  });
});
