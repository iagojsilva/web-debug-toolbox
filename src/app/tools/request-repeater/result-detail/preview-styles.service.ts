import { Injectable, inject } from '@angular/core';
import { TauriService, toAppError } from '../../../core/tauri.service';
import { FetchedStylesheet, HeaderPair } from '../request-repeater.models';

/** Cached entries kept before the cache starts over. */
const MAX_CACHE_ENTRIES = 300;

/**
 * Loads stylesheets for the HTML preview through the backend, caching each one so that clicking
 * through rows of the same site fetches its CSS only once. Failed loads are not cached.
 */
@Injectable({ providedIn: 'root' })
export class PreviewStylesService {
  private readonly tauri = inject(TauriService);
  private readonly cache = new Map<string, Promise<FetchedStylesheet>>();

  /** Resolves with one entry per URL, in the same order. Never rejects. */
  load(urls: string[], headers: HeaderPair[], acceptInvalidCerts: boolean): Promise<FetchedStylesheet[]> {
    const headerKey = JSON.stringify(headers.map((h) => [h.name.toLowerCase(), h.value]));
    const keyOf = (url: string) => `${url}\n${headerKey}`;

    const missing = urls.filter((u) => !this.cache.has(keyOf(u)));
    if (missing.length > 0) {
      if (this.cache.size + missing.length > MAX_CACHE_ENTRIES) {
        this.cache.clear();
      }
      const batch = this.tauri.invoke<FetchedStylesheet[]>('repeater_fetch_stylesheets', {
        req: { urls: missing, headers, acceptInvalidCerts },
      });
      missing.forEach((url, i) => {
        const key = keyOf(url);
        const entry = batch.then(
          (list) => list[i] ?? { url, css: null, error: 'No response for this stylesheet' },
          (e: unknown) => ({ url, css: null, error: toAppError(e).message }),
        );
        this.cache.set(key, entry);
        void entry.then((s) => {
          if (s.css === null && this.cache.get(key) === entry) this.cache.delete(key);
        });
      });
    }

    return Promise.all(urls.map((u) => this.cache.get(keyOf(u))!)).then((list) =>
      // Report the URL as the frontend resolved it (the backend may normalize it).
      list.map((s, i) => ({ ...s, url: urls[i] })),
    );
  }
}
