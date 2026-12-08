import { memoryStorage } from '../request-repeater/repeater-persistence.spec';
import { MAX_RECENT_PATHS, RECENT_PATHS_KEY, addRecentPath, loadRecentPaths, saveRecentPaths } from './secret-scanner-persistence';

describe('secret scanner recent-path persistence', () => {
  it('round-trips recent paths', () => {
    const s = memoryStorage();
    saveRecentPaths(s, ['~/a', '~/b']);
    expect(loadRecentPaths(s)).toEqual(['~/a', '~/b']);
  });

  it('returns [] when nothing usable is saved', () => {
    expect(loadRecentPaths(null)).toEqual([]);
    expect(loadRecentPaths(memoryStorage())).toEqual([]);
    expect(loadRecentPaths(memoryStorage({ [RECENT_PATHS_KEY]: '{not json' }))).toEqual([]);
    expect(loadRecentPaths(memoryStorage({ [RECENT_PATHS_KEY]: '42' }))).toEqual([]);
  });

  it('drops non-string and blank entries on load', () => {
    const raw = JSON.stringify(['~/a', 42, '', '  ', null, '~/b']);
    expect(loadRecentPaths(memoryStorage({ [RECENT_PATHS_KEY]: raw }))).toEqual(['~/a', '~/b']);
  });

  describe('addRecentPath', () => {
    it('prepends a new path', () => {
      expect(addRecentPath(['~/a'], '~/b')).toEqual(['~/b', '~/a']);
    });

    it('moves an existing path to the front without duplicating', () => {
      expect(addRecentPath(['~/a', '~/b', '~/c'], '~/b')).toEqual(['~/b', '~/a', '~/c']);
    });

    it('trims and ignores blank paths', () => {
      expect(addRecentPath(['~/a'], '  ~/b  ')).toEqual(['~/b', '~/a']);
      expect(addRecentPath(['~/a'], '   ')).toEqual(['~/a']);
    });

    it('caps the list length', () => {
      const many = Array.from({ length: MAX_RECENT_PATHS }, (_, i) => `~/p${i}`);
      const result = addRecentPath(many, '~/new');
      expect(result.length).toBe(MAX_RECENT_PATHS);
      expect(result[0]).toBe('~/new');
      expect(result).not.toContain(`~/p${MAX_RECENT_PATHS - 1}`);
    });
  });
});
