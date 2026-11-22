// Mirrors src-tauri/src/tools/proxy/models.rs.

export interface ProxyConfig {
  port: number;
  /** Accept invalid/self-signed certificates from upstream servers. */
  acceptInvalidCerts: boolean;
  /** Host patterns whose requests are recorded; empty records everything. */
  scope: string[];
}

export const DEFAULT_PROXY_PORT = 8888;
export const DEFAULT_PROXY_CONFIG: ProxyConfig = { port: DEFAULT_PROXY_PORT, acceptInvalidCerts: false, scope: [] };

/** Host the proxy answers itself (info page, `/ca.crt` download). */
export const PROXY_MAGIC_HOST = 'wdt.proxy';

export interface ProxyStatus {
  running: boolean;
  port: number | null;
  caCertPath: string | null;
}

export interface HeaderPair {
  name: string;
  value: string;
}

export interface CapturedBody {
  sizeBytes: number; // on the wire (still compressed)
  text: string | null; // decoded, <= 1 MiB
  isBinary: boolean;
  truncated: boolean;
  decodedFrom: string | null; // gzip / br / deflate
  decodeError: string | null;
}

export interface CapturedRequest {
  id: number;
  startedAt: number; // unix ms
  method: string;
  url: string;
  headers: HeaderPair[];
  body: CapturedBody;
}

export interface CapturedResponse {
  status: number;
  headers: HeaderPair[];
  body: CapturedBody;
  durationMs: number;
}

export type ProxyEvent =
  | { type: 'request'; request: CapturedRequest }
  | { type: 'response'; id: number; response: CapturedResponse }
  | { type: 'failed'; id: number; error: string; durationMs: number; response: CapturedResponse | null };

/** One row of the history: a request and, once known, its outcome. */
export interface ProxyEntry {
  /** Unique across proxy restarts (the backend id restarts at 1). */
  key: number;
  id: number;
  request: CapturedRequest;
  host: string;
  /** Path + query. */
  path: string;
  /** Host name without port (for scope matching). */
  hostname: string;
  response: CapturedResponse | null;
  error: string | null;
  durationMs: number | null;
  state: 'pending' | 'done' | 'failed';
}
