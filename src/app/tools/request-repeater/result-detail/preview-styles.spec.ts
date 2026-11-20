import { CSP_META } from './body-view';
import {
  MAX_PREVIEW_STYLESHEETS,
  buildStyledSrcdoc,
  escapeStyleText,
  findStylesheetLinks,
  forwardedHeaders,
} from './preview-styles';

const PAGE = 'https://shop.test/products/item?id=1';

describe('preview styles', () => {
  describe('findStylesheetLinks', () => {
    it('resolves stylesheet links against the page URL, in order, without duplicates', () => {
      const html = `<html><head>
        <link rel="stylesheet" href="/resources/css/labs.css">
        <link rel="icon" href="/favicon.ico">
        <link href="theme.css" rel="Stylesheet preload">
        <link rel="alternate stylesheet" href="/alt.css">
        <link rel="stylesheet" href="https://cdn.test/x.css">
        <link rel="stylesheet" href="/resources/css/labs.css">
        <link rel="stylesheet" href="data:text/css,a{}">
        <link rel="stylesheet" href="">
      </head><body><link rel="stylesheet" href="late.css"></body></html>`;
      expect(findStylesheetLinks(html, PAGE)).toEqual([
        'https://shop.test/resources/css/labs.css',
        'https://shop.test/products/theme.css',
        'https://cdn.test/x.css',
        'https://shop.test/products/late.css',
      ]);
    });

    it('honors <base href>', () => {
      const html = '<head><base href="https://static.test/v2/"><link rel="stylesheet" href="a.css"></head>';
      expect(findStylesheetLinks(html, PAGE)).toEqual(['https://static.test/v2/a.css']);
    });

    it('returns nothing for pages without stylesheets', () => {
      expect(findStylesheetLinks('<p>hello</p>', PAGE)).toEqual([]);
    });

    it(`stops at ${MAX_PREVIEW_STYLESHEETS} stylesheets`, () => {
      const links = Array.from({ length: 40 }, (_, i) => `<link rel="stylesheet" href="/${i}.css">`).join('');
      expect(findStylesheetLinks(links, PAGE).length).toBe(MAX_PREVIEW_STYLESHEETS);
    });
  });

  describe('buildStyledSrcdoc', () => {
    it('replaces loaded links with <style> in place, keeping media, and puts the CSP first', () => {
      const html = `<!DOCTYPE html><html><head><title>T</title>
        <link rel="stylesheet" href="/a.css" media="print">
        <link rel="stylesheet" href="/missing.css">
        </head><body><p>x</p></body></html>`;
      const out = buildStyledSrcdoc(html, PAGE, new Map([['https://shop.test/a.css', 'p{color:red}']]));

      expect(out.startsWith('<!DOCTYPE html><html><head><meta http-equiv="Content-Security-Policy"')).toBeTrue();
      const doc = new DOMParser().parseFromString(out, 'text/html');
      expect(doc.head.firstElementChild?.outerHTML).toBe(new DOMParser().parseFromString(CSP_META, 'text/html').head.innerHTML);
      const style = doc.querySelector('style')!;
      expect(style.textContent).toBe('p{color:red}');
      expect(style.getAttribute('media')).toBe('print');
      expect(style.getAttribute('data-href')).toBe('https://shop.test/a.css');
      // The style sits where the link was: after <title>.
      expect(style.previousElementSibling?.tagName).toBe('TITLE');
      // Links that were not loaded stay (the CSP blocks them).
      expect(doc.querySelector('link[href="/missing.css"]')).not.toBeNull();
      expect(doc.body.textContent).toContain('x');
    });

    it('omits the doctype when the page had none', () => {
      const out = buildStyledSrcdoc('<p>x</p>', PAGE, new Map());
      expect(out.startsWith('<html><head><meta')).toBeTrue();
    });

    it('cannot be broken out of with </style> in the CSS', () => {
      const out = buildStyledSrcdoc(
        '<link rel="stylesheet" href="/a.css">',
        PAGE,
        new Map([['https://shop.test/a.css', 'a{}</style><img src=x onerror=alert(1)>']]),
      );
      const doc = new DOMParser().parseFromString(out, 'text/html');
      expect(doc.querySelector('img')).toBeNull();
      expect(doc.querySelectorAll('style').length).toBe(1);
    });
  });

  it('escapes closing style tags case-insensitively', () => {
    expect(escapeStyleText('a</style>b</STYLE>')).toBe('a<\\/style>b<\\/STYLE>');
  });

  it('forwards only cookie, authorization and user-agent headers', () => {
    const headers = [
      { name: 'Cookie', value: 'a=1' },
      { name: 'Accept', value: 'text/html' },
      { name: 'authorization', value: 'Bearer t' },
      { name: 'User-Agent', value: 'UA' },
    ];
    expect(forwardedHeaders(headers).map((h) => h.name)).toEqual(['Cookie', 'authorization', 'User-Agent']);
  });
});
