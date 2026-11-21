import { SIDEBAR_VISIBLE_KEY, loadSidebarVisible, saveSidebarVisible } from './sidebar-state';

class MemoryStorage implements Storage {
  private readonly map = new Map<string, string>();
  get length(): number {
    return this.map.size;
  }
  clear(): void {
    this.map.clear();
  }
  getItem(key: string): string | null {
    return this.map.get(key) ?? null;
  }
  key(i: number): string | null {
    return [...this.map.keys()][i] ?? null;
  }
  removeItem(key: string): void {
    this.map.delete(key);
  }
  setItem(key: string, value: string): void {
    this.map.set(key, value);
  }
}

describe('sidebar state', () => {
  it('defaults to hidden', () => {
    expect(loadSidebarVisible(new MemoryStorage())).toBeFalse();
    expect(loadSidebarVisible(null)).toBeFalse();
  });

  it('round-trips the saved value', () => {
    const s = new MemoryStorage();
    saveSidebarVisible(s, true);
    expect(s.getItem(SIDEBAR_VISIBLE_KEY)).toBe('true');
    expect(loadSidebarVisible(s)).toBeTrue();
    saveSidebarVisible(s, false);
    expect(loadSidebarVisible(s)).toBeFalse();
  });

  it('treats unexpected values as hidden', () => {
    const s = new MemoryStorage();
    s.setItem(SIDEBAR_VISIBLE_KEY, 'yes');
    expect(loadSidebarVisible(s)).toBeFalse();
  });

  it('survives a storage that throws', () => {
    const broken = new MemoryStorage();
    broken.getItem = () => {
      throw new Error('blocked');
    };
    broken.setItem = () => {
      throw new Error('quota');
    };
    expect(loadSidebarVisible(broken)).toBeFalse();
    expect(() => saveSidebarVisible(broken, true)).not.toThrow();
  });
});
