import { memoryStorage } from '../request-repeater/repeater-persistence.spec';
import { SWAPPER_KEY, emptySwapper, loadSwapper, saveSwapper } from './swapper-persistence';
import { swapReq } from './swap-parts.spec';

describe('swapper persistence', () => {
  it('defaults when nothing or junk is saved', () => {
    expect(loadSwapper(null)).toEqual(emptySwapper());
    expect(loadSwapper(memoryStorage({ [SWAPPER_KEY]: 'nope' }))).toEqual(emptySwapper());
  });

  it('round-trips and repairs fields', () => {
    const s = memoryStorage();
    const state = { ...emptySwapper(), slots: { A: swapReq({ body: 'x' }), B: null }, base: 'B' as const, checked: ['cookie|s|0'] };
    saveSwapper(s, state);
    expect(loadSwapper(s)).toEqual(state);

    s.setItem(
      SWAPPER_KEY,
      JSON.stringify({
        slots: { A: { method: 'GET', url: 'https://a.test/', headers: [{ name: 'X', value: '1' }, { name: 2 }] }, B: { url: 1 } },
        base: 'C',
        checked: ['k', 3],
        options: { followRedirects: true, acceptInvalidCerts: 'x' },
      }),
    );
    const loaded = loadSwapper(s);
    expect(loaded.slots.A).toEqual(swapReq({ url: 'https://a.test/', headers: [{ name: 'X', value: '1' }] }));
    expect(loaded.slots.B).toBeNull();
    expect(loaded.base).toBe('A');
    expect(loaded.checked).toEqual(['k']);
    expect(loaded.options).toEqual({ followRedirects: true, acceptInvalidCerts: false });
  });

  it('ignores storage failures', () => {
    const s = memoryStorage();
    s.setItem = () => {
      throw new Error('quota');
    };
    expect(() => saveSwapper(s, emptySwapper())).not.toThrow();
  });
});
