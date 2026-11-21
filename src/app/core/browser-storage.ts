/** The webview's localStorage, or null where it is unavailable (it can throw when blocked). */
export function browserStorage(): Storage | null {
  try {
    return globalThis.localStorage ?? null;
  } catch {
    return null;
  }
}
