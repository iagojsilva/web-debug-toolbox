// Saves the Request Repeater form (not the results) in the webview's localStorage, so it survives
// restarts. Pure functions plus an injection token; tests: repeater-persistence.spec.ts.
import { InjectionToken } from '@angular/core';
import { browserStorage } from '../../core/browser-storage';
import { DEFAULT_FORM_OPTIONS, HTTP_METHODS, HeaderPair, HttpMethod, RepeaterFormOptions } from './request-repeater.models';

export const REPEATER_FORM_KEY = 'wdt.repeater.form';

/** Where the form is saved; tests provide their own (or null to disable saving). */
export const REPEATER_STORAGE = new InjectionToken<Storage | null>('REPEATER_STORAGE', {
  providedIn: 'root',
  factory: browserStorage,
});

export interface SavedRepeaterForm {
  template: string;
  method: HttpMethod;
  bodyText: string;
  valuesText: string;
  options: RepeaterFormOptions;
  headers: HeaderPair[];
  /** Text of the "insert into URL" input. */
  snippet: string;
}

const str = (v: unknown, fallback = ''): string => (typeof v === 'string' ? v : fallback);
const bool = (v: unknown, fallback: boolean): boolean => (typeof v === 'boolean' ? v : fallback);
const num = (v: unknown, fallback: number | null): number | null =>
  v === null || (typeof v === 'number' && Number.isFinite(v)) ? (v as number | null) : fallback;

/** Reads the saved form; null when nothing usable is saved. Unknown or wrong-typed fields fall back to defaults. */
export function loadRepeaterForm(storage: Storage | null): SavedRepeaterForm | null {
  let raw: unknown;
  try {
    const text = storage?.getItem(REPEATER_FORM_KEY);
    if (!text) return null;
    raw = JSON.parse(text);
  } catch {
    return null;
  }
  if (typeof raw !== 'object' || raw === null) return null;
  const r = raw as Record<string, unknown>;
  const o = (typeof r['options'] === 'object' && r['options'] !== null ? r['options'] : {}) as Record<string, unknown>;
  const d = DEFAULT_FORM_OPTIONS;
  return {
    template: str(r['template']),
    method: HTTP_METHODS.includes(r['method'] as HttpMethod) ? (r['method'] as HttpMethod) : 'GET',
    bodyText: str(r['bodyText']),
    valuesText: str(r['valuesText']),
    options: {
      concurrency: num(o['concurrency'], d.concurrency),
      delayMs: num(o['delayMs'], d.delayMs),
      timeoutSecs: num(o['timeoutSecs'], d.timeoutSecs),
      urlEncode: bool(o['urlEncode'], d.urlEncode),
      trimValues: bool(o['trimValues'], d.trimValues),
      skipEmpty: bool(o['skipEmpty'], d.skipEmpty),
      followRedirects: bool(o['followRedirects'], d.followRedirects),
      acceptInvalidCerts: bool(o['acceptInvalidCerts'], d.acceptInvalidCerts),
    },
    headers: Array.isArray(r['headers'])
      ? r['headers']
          .filter((h): h is Record<string, unknown> => typeof h === 'object' && h !== null)
          .map((h) => ({ name: str(h['name']), value: str(h['value']) }))
      : [],
    snippet: str(r['snippet']),
  };
}

/** Saves the form. Failures (storage full or blocked) are ignored: the form just isn't remembered. */
export function saveRepeaterForm(storage: Storage | null, form: SavedRepeaterForm): void {
  try {
    storage?.setItem(REPEATER_FORM_KEY, JSON.stringify(form));
  } catch {
    // ignore
  }
}
