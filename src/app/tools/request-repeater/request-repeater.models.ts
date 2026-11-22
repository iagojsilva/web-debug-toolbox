// Mirrors src-tauri/src/tools/request_repeater/models.rs (serde camelCase).

export interface HeaderPair {
  name: string;
  value: string;
}

export interface RepeaterOptions {
  concurrency: number; // 1..=50
  delayMs: number; // 0..=60000
  timeoutSecs: number; // 1..=300
  urlEncode: boolean;
  trimValues: boolean;
  skipEmpty: boolean;
  followRedirects: boolean;
  acceptInvalidCerts: boolean;
  headers: HeaderPair[];
}

export type HttpMethod = 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE' | 'HEAD' | 'OPTIONS';
export const HTTP_METHODS: readonly HttpMethod[] = ['GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS'];

/** Methods that send the body: POST, PUT, PATCH and DELETE (not GET, HEAD or OPTIONS). */
const BODY_METHODS: ReadonlySet<string> = new Set(['POST', 'PUT', 'PATCH', 'DELETE']);

/** Whether requests of this method carry the body. */
export function methodHasBody(method: HttpMethod | undefined): boolean {
  return method !== undefined && BODY_METHODS.has(method);
}

export function isHttpMethod(value: unknown): value is HttpMethod {
  return typeof value === 'string' && (HTTP_METHODS as readonly string[]).includes(value);
}

export interface RepeaterRequest {
  urlTemplate: string;
  method: HttpMethod;
  /** Body with [PLACEHOLDER]s; null for methods without a body or an empty body. */
  bodyTemplate: string | null;
  values: string[]; // raw lines; backend applies trim/skip/encode
  options: RepeaterOptions;
}

export interface RepeaterResult {
  value: string; // processed value before URL-encoding
  method: string; // an HttpMethod
  url: string; // URL actually requested
  requestBody: string | null; // body actually sent (methods with a body), after substitution
  finalUrl: string | null; // after redirects
  status: number | null;
  durationMs: number; // dispatch -> body fully read
  sizeBytes: number | null; // full body size
  contentType: string | null;
  requestHeaders: HeaderPair[]; // incl. User-Agent actually sent
  responseHeaders: HeaderPair[];
  body: string | null; // <= 1 MiB, UTF-8 only
  isBinary: boolean;
  truncated: boolean;
  error: string | null;
  cancelled: boolean;
}

export interface RunSummary {
  total: number;
  ok: number; // ok = got any HTTP status
  errors: number;
  cancelled: number;
  durationMs: number;
}

export type RepeaterEvent =
  | { type: 'started'; index: number }
  | { type: 'finished'; index: number; result: RepeaterResult }
  | { type: 'done'; summary: RunSummary };

/** Mirrors `stylesheets::FetchedStylesheet` (returned by `repeater_fetch_stylesheets`). */
export interface FetchedStylesheet {
  url: string;
  css: string | null; // @imports already inlined
  error: string | null;
}

// ---- Frontend-only types ----

export type RowStatus = 'pending' | 'running' | 'done';

export interface RepeaterRow {
  /** 0-based position in the processed value list. */
  index: number;
  /** Processed value (after trim), before URL-encoding. */
  value: string;
  status: RowStatus;
  result: RepeaterResult | null;
}

/** Option values as edited in the form (numbers may be null while the user edits). */
export interface RepeaterFormOptions {
  concurrency: number | null;
  delayMs: number | null;
  timeoutSecs: number | null;
  urlEncode: boolean;
  trimValues: boolean;
  skipEmpty: boolean;
  followRedirects: boolean;
  acceptInvalidCerts: boolean;
}

export interface HeaderRow {
  id: number;
  name: string;
  value: string;
}

export interface RepeaterFormErrors {
  template?: string;
  body?: string;
  values?: string;
  concurrency?: string;
  delayMs?: string;
  timeoutSecs?: string;
  /** Error per header row, keyed by HeaderRow.id. */
  headers: Record<number, string>;
}

export type ResultFilter = 'all' | '2xx' | '3xx' | '4xx' | '5xx' | 'errors' | 'anomalies';

export const DEFAULT_FORM_OPTIONS: RepeaterFormOptions = {
  concurrency: 5,
  delayMs: 0,
  timeoutSecs: 10,
  urlEncode: false,
  trimValues: true,
  skipEmpty: true,
  followRedirects: true,
  acceptInvalidCerts: false,
};

export const PLACEHOLDER = '[PLACEHOLDER]';
export const MAX_VALUES = 1000;
/** Largest body template, in UTF-8 bytes (same limit as the backend). */
export const MAX_BODY_BYTES = 1_048_576;
/** Content-Type the backend sends with a request body when no Content-Type header is set. */
export const FORM_CONTENT_TYPE = 'application/x-www-form-urlencoded';
