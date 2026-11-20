// Pure helpers for the Body tab of the result detail pane (§7.7).
import { RepeaterResult } from '../request-repeater.models';

export type BodyView = 'json' | 'html' | 'raw';

export const CSP_META =
  '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; style-src \'unsafe-inline\'; img-src data:">';

type BodyResult = Pick<RepeaterResult, 'body' | 'contentType'>;

/** Pretty-printed JSON, or null when the body is not valid JSON. */
export function prettyJson(body: string | null | undefined): string | null {
  if (body === null || body === undefined || body.trim() === '') {
    return null;
  }
  try {
    return JSON.stringify(JSON.parse(body), null, 2);
  } catch {
    return null;
  }
}

/**
 * Pretty JSON is available when the content type contains "json" (and the body parses)
 * or the body parses as JSON. HTML when the content type contains "text/html". Raw always.
 */
export function availableViews(result: BodyResult | null | undefined): BodyView[] {
  const views: BodyView[] = [];
  if (!result || result.body === null) {
    return ['raw'];
  }
  const ct = (result.contentType ?? '').toLowerCase();
  if (prettyJson(result.body) !== null) {
    views.push('json');
  }
  if (ct.includes('text/html')) {
    views.push('html');
  }
  views.push('raw');
  return views;
}

/** Pretty JSON if available, otherwise HTML if available, otherwise Raw. */
export function defaultView(result: BodyResult | null | undefined): BodyView {
  return availableViews(result)[0];
}

/**
 * srcdoc for the sandboxed preview: the CSP meta is injected at the very start of the document,
 * right after the doctype when there is one (a meta before the doctype would put the preview in
 * quirks mode and change how the page's CSS renders).
 */
export function buildSrcdoc(body: string): string {
  const doctype = /^﻿?\s*<!doctype[^>]*>/i.exec(body);
  if (doctype) {
    return doctype[0] + CSP_META + body.slice(doctype[0].length);
  }
  return CSP_META + body;
}
