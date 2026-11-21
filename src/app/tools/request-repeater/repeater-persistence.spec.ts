import { DEFAULT_FORM_OPTIONS } from './request-repeater.models';
import { REPEATER_FORM_KEY, SavedRepeaterForm, loadRepeaterForm, saveRepeaterForm } from './repeater-persistence';

export function memoryStorage(initial: Record<string, string> = {}): Storage {
  const map = new Map(Object.entries(initial));
  return {
    get length() {
      return map.size;
    },
    clear: () => map.clear(),
    getItem: (k) => map.get(k) ?? null,
    key: (i) => [...map.keys()][i] ?? null,
    removeItem: (k) => void map.delete(k),
    setItem: (k, v) => void map.set(k, v),
  };
}

const FORM: SavedRepeaterForm = {
  template: 'https://x.test/[PLACEHOLDER]',
  method: 'POST',
  bodyText: 'a=[PLACEHOLDER]',
  valuesText: '1\n2',
  options: { ...DEFAULT_FORM_OPTIONS, concurrency: 9, urlEncode: true, delayMs: null },
  headers: [{ name: 'Cookie', value: 's=1' }],
  snippet: '%2f%2e%2e%2f',
};

describe('repeater persistence', () => {
  it('round-trips the form', () => {
    const s = memoryStorage();
    saveRepeaterForm(s, FORM);
    expect(loadRepeaterForm(s)).toEqual(FORM);
  });

  it('returns null when nothing usable is saved', () => {
    expect(loadRepeaterForm(null)).toBeNull();
    expect(loadRepeaterForm(memoryStorage())).toBeNull();
    expect(loadRepeaterForm(memoryStorage({ [REPEATER_FORM_KEY]: '{not json' }))).toBeNull();
    expect(loadRepeaterForm(memoryStorage({ [REPEATER_FORM_KEY]: '42' }))).toBeNull();
  });

  it('falls back to defaults for missing or wrong-typed fields', () => {
    const s = memoryStorage({
      [REPEATER_FORM_KEY]: JSON.stringify({
        template: 5,
        method: 'DELETE',
        options: { concurrency: 'x', urlEncode: 'yes', followRedirects: false },
        headers: [{ name: 'A', value: 1 }, null, 'x'],
      }),
    });
    expect(loadRepeaterForm(s)).toEqual({
      template: '',
      method: 'GET',
      bodyText: '',
      valuesText: '',
      options: { ...DEFAULT_FORM_OPTIONS, followRedirects: false },
      headers: [{ name: 'A', value: '' }],
      snippet: '',
    });
  });

  it('ignores storage errors', () => {
    const s = memoryStorage();
    s.setItem = () => {
      throw new Error('quota');
    };
    s.getItem = () => {
      throw new Error('blocked');
    };
    expect(() => saveRepeaterForm(s, FORM)).not.toThrow();
    expect(loadRepeaterForm(s)).toBeNull();
  });
});
