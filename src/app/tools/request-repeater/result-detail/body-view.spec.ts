import { CSP_META, availableViews, buildSrcdoc, defaultView, prettyJson } from './body-view';

describe('body view helpers', () => {
  it('pretty-prints JSON and rejects non-JSON', () => {
    expect(prettyJson('{"a":1}')).toBe('{\n  "a": 1\n}');
    expect(prettyJson('<html>')).toBeNull();
    expect(prettyJson('')).toBeNull();
    expect(prettyJson(null)).toBeNull();
  });

  it('offers Pretty JSON when the body parses as JSON', () => {
    const r = { body: '[1,2]', contentType: 'text/plain' };
    expect(availableViews(r)).toEqual(['json', 'raw']);
    expect(defaultView(r)).toBe('json');
  });

  it('offers HTML preview for text/html', () => {
    const r = { body: '<p>hi</p>', contentType: 'text/html; charset=utf-8' };
    expect(availableViews(r)).toEqual(['html', 'raw']);
    expect(defaultView(r)).toBe('html');
  });

  it('falls back to Raw', () => {
    expect(defaultView({ body: 'plain', contentType: 'text/plain' })).toBe('raw');
    expect(defaultView({ body: null, contentType: null })).toBe('raw');
    expect(defaultView(null)).toBe('raw');
  });

  it('injects the CSP meta at the start of the srcdoc', () => {
    const doc = buildSrcdoc('<html><body>x</body></html>');
    expect(doc.startsWith(CSP_META)).toBeTrue();
    expect(CSP_META).toContain("default-src 'none'; style-src 'unsafe-inline'; img-src data:");
  });

  it('keeps the doctype first so the preview is not in quirks mode', () => {
    expect(buildSrcdoc('<!DOCTYPE html>\n<html></html>')).toBe('<!DOCTYPE html>' + CSP_META + '\n<html></html>');
    expect(buildSrcdoc('  <!doctype HTML><p>x')).toBe('  <!doctype HTML>' + CSP_META + '<p>x');
  });
});
