/** Error shape produced by the Rust `AppError` enum (`#[serde(tag = "kind", content = "message")]`). */
export type AppErrorKind = 'validation' | 'io' | 'http' | 'internal';

export interface AppError {
  kind: AppErrorKind;
  message: string;
}

const KINDS: ReadonlyArray<string> = ['validation', 'io', 'http', 'internal'];

/** Normalizes anything thrown by `invoke` (AppError object, string, Error, ...) into an AppError. */
export function toAppError(e: unknown): AppError {
  if (e !== null && typeof e === 'object') {
    const obj = e as { kind?: unknown; message?: unknown };
    if (typeof obj.kind === 'string' && typeof obj.message === 'string') {
      const kind = KINDS.includes(obj.kind) ? (obj.kind as AppErrorKind) : 'internal';
      return { kind, message: obj.message };
    }
    if (e instanceof Error) {
      return { kind: 'internal', message: e.message || String(e) };
    }
    if (typeof obj.message === 'string') {
      return { kind: 'internal', message: obj.message };
    }
    try {
      return { kind: 'internal', message: JSON.stringify(e) };
    } catch {
      return { kind: 'internal', message: String(e) };
    }
  }
  if (typeof e === 'string') {
    return { kind: 'internal', message: e };
  }
  return { kind: 'internal', message: e === undefined ? 'Unknown error' : String(e) };
}
