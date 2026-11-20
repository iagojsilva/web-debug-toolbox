// Pure helpers that make the sandboxed HTML preview show the page's external stylesheets.
// The preview may not load anything itself (CSP), so the stylesheets are fetched by the backend
// and inlined as <style> elements. Tests: preview-styles.spec.ts.
import { CSP_META } from './body-view';

/** Most stylesheets loaded for one preview (matches the backend's limit). */
export const MAX_PREVIEW_STYLESHEETS = 30;

/** Request headers worth forwarding when fetching a page's stylesheets. */
const FORWARDED_HEADERS = new Set(['cookie', 'authorization', 'user-agent']);

export function forwardedHeaders<T extends { name: string }>(headers: ReadonlyArray<T>): T[] {
  return headers.filter((h) => FORWARDED_HEADERS.has(h.name.toLowerCase()));
}

function parse(html: string): Document {
  // DOMParser documents are inert: nothing is fetched and no scripts run.
  return new DOMParser().parseFromString(html, 'text/html');
}

function isStylesheetLink(el: Element): boolean {
  const rel = (el.getAttribute('rel') ?? '').toLowerCase().split(/\s+/);
  return rel.includes('stylesheet') && !rel.includes('alternate') && !!el.getAttribute('href')?.trim();
}

/** The URL relative links resolve against: the page URL, or its <base href> when present. */
function baseUrl(doc: Document, pageUrl: string): string {
  const href = doc.querySelector('base[href]')?.getAttribute('href');
  if (href) {
    try {
      return new URL(href, pageUrl).href;
    } catch {
      // fall through to the page URL
    }
  }
  return pageUrl;
}

function resolveHttp(href: string, base: string): string | null {
  try {
    const u = new URL(href.trim(), base);
    return u.protocol === 'http:' || u.protocol === 'https:' ? u.href : null;
  } catch {
    return null;
  }
}

/** Absolute http(s) URLs of the page's stylesheet links, in document order, without duplicates. */
export function findStylesheetLinks(html: string, pageUrl: string): string[] {
  const doc = parse(html);
  const base = baseUrl(doc, pageUrl);
  const urls: string[] = [];
  for (const link of Array.from(doc.querySelectorAll('link[href]'))) {
    if (!isStylesheetLink(link)) continue;
    const url = resolveHttp(link.getAttribute('href')!, base);
    if (url && !urls.includes(url)) urls.push(url);
    if (urls.length >= MAX_PREVIEW_STYLESHEETS) break;
  }
  return urls;
}

/** Keeps CSS from closing the <style> element it is placed in. */
export function escapeStyleText(css: string): string {
  return css.replace(/<\/(style)/gi, '<\\/$1');
}

/**
 * srcdoc for the preview with each stylesheet link replaced by a <style> holding its CSS
 * (links whose CSS is not in `cssByUrl` are left as they are; the CSP blocks them).
 * The CSP meta is the first element of <head>, and the doctype is kept so the page renders in the
 * same mode as in a browser.
 */
export function buildStyledSrcdoc(html: string, pageUrl: string, cssByUrl: ReadonlyMap<string, string>): string {
  const doc = parse(html);
  const base = baseUrl(doc, pageUrl);

  for (const link of Array.from(doc.querySelectorAll('link[href]'))) {
    if (!isStylesheetLink(link)) continue;
    const url = resolveHttp(link.getAttribute('href')!, base);
    const css = url === null ? undefined : cssByUrl.get(url);
    if (css === undefined) continue;
    const style = doc.createElement('style');
    const media = link.getAttribute('media');
    if (media) style.setAttribute('media', media);
    style.setAttribute('data-href', url!);
    style.textContent = escapeStyleText(css);
    link.replaceWith(style);
  }

  const csp = parse(CSP_META).head.firstElementChild;
  if (csp) doc.head.prepend(doc.importNode(csp, true));

  const doctype = doc.doctype ? `<!DOCTYPE ${doc.doctype.name}>` : '';
  return doctype + doc.documentElement.outerHTML;
}
