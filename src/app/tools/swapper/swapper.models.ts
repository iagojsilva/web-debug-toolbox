// Mirrors src-tauri/src/tools/swapper/models.rs (responses reuse the proxy's types).
import { CapturedResponse, HeaderPair } from '../proxy/proxy.models';

export type { CapturedResponse, HeaderPair };

export type Slot = 'A' | 'B';

/** A request held in a Swapper slot. */
export interface SwapRequest {
  method: string;
  url: string;
  headers: HeaderPair[];
  /** Body text, or null when there is none (or it could not be kept). */
  body: string | null;
  /** Why the original body is not available (binary, cut…), if so. */
  bodyNote: string | null;
}

export type PartKind = 'path' | 'query' | 'cookie' | 'header' | 'body';

export const PART_KINDS: readonly PartKind[] = ['path', 'query', 'cookie', 'header', 'body'];

export const PART_KIND_LABELS: Record<PartKind, string> = {
  path: 'Path segments',
  query: 'Query parameters',
  cookie: 'Cookies',
  header: 'Headers',
  body: 'Body fields',
};

/** One swappable value of a request. */
export interface Part {
  kind: PartKind;
  /** Display name (header names keep their case; path segments are "1", "2"…). */
  name: string;
  /** Kind + matching name + occurrence, e.g. `header|x-token|0`. */
  key: string;
  /** Raw value as it appears in the request (query/form values stay percent-encoded). */
  value: string;
  /** Query/form pair without `=`. */
  bare?: boolean;
  /** Body field from a JSON body: `value` is the JSON text of the field. */
  json?: boolean;
}

export type SwapStatus = 'differs' | 'same' | 'add' | 'remove';

/** A row of the swap table: a name and its value in the base and the other request. */
export interface SwapItem {
  key: string;
  kind: PartKind;
  name: string;
  base: Part | null;
  other: Part | null;
  /** differs/same: in both; add: only in the other; remove: only in the base. */
  status: SwapStatus;
}

export interface SwapperSendRequest {
  method: string;
  url: string;
  headers: HeaderPair[];
  body: string | null;
  followRedirects: boolean;
  acceptInvalidCerts: boolean;
}

export interface SwapperResult {
  response: CapturedResponse | null;
  finalUrl: string | null;
  error: string | null;
  sentHeaders: HeaderPair[];
  durationMs: number;
}

export interface SwapperOptions {
  followRedirects: boolean;
  acceptInvalidCerts: boolean;
}

export const DEFAULT_SWAPPER_OPTIONS: SwapperOptions = { followRedirects: false, acceptInvalidCerts: false };
