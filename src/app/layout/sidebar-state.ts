/** localStorage key for whether the sidebar is shown. Kept in the webview's own storage. */
export const SIDEBAR_VISIBLE_KEY = 'wdt.sidebarVisible';

export { browserStorage } from '../core/browser-storage';

/** Saved sidebar visibility; hidden when nothing (or something unreadable) is saved. */
export function loadSidebarVisible(storage: Storage | null): boolean {
  try {
    return storage?.getItem(SIDEBAR_VISIBLE_KEY) === 'true';
  } catch {
    return false;
  }
}

export function saveSidebarVisible(storage: Storage | null, visible: boolean): void {
  try {
    storage?.setItem(SIDEBAR_VISIBLE_KEY, String(visible));
  } catch {
    // Storage full or blocked: the state simply isn't remembered.
  }
}
