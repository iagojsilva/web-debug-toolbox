import { memoryStorage } from '../request-repeater/repeater-persistence.spec';
import { DEFAULT_PROXY_CONFIG } from './proxy.models';
import { PROXY_CONFIG_KEY, loadProxyConfig, saveProxyConfig, validPort } from './proxy-config';

describe('proxy config', () => {
  it('defaults when nothing or junk is saved', () => {
    expect(loadProxyConfig(null)).toEqual(DEFAULT_PROXY_CONFIG);
    expect(loadProxyConfig(memoryStorage())).toEqual(DEFAULT_PROXY_CONFIG);
    expect(loadProxyConfig(memoryStorage({ [PROXY_CONFIG_KEY]: '{bad' }))).toEqual(DEFAULT_PROXY_CONFIG);
  });

  it('round-trips and repairs invalid fields', () => {
    const s = memoryStorage();
    saveProxyConfig(s, { port: 9000, acceptInvalidCerts: true, scope: ['*.a.test'] });
    expect(loadProxyConfig(s)).toEqual({ port: 9000, acceptInvalidCerts: true, scope: ['*.a.test'] });

    s.setItem(PROXY_CONFIG_KEY, JSON.stringify({ port: 70000, acceptInvalidCerts: 'yes', scope: 'a.test' }));
    expect(loadProxyConfig(s)).toEqual(DEFAULT_PROXY_CONFIG);

    // Saved scope entries are normalized; invalid ones and duplicates are dropped.
    s.setItem(PROXY_CONFIG_KEY, JSON.stringify({ scope: ['A.test', 'a.test:80', 3, 'bad host', '*'] }));
    expect(loadProxyConfig(s).scope).toEqual(['a.test']);
  });

  it('ignores storage failures', () => {
    const broken = memoryStorage();
    broken.setItem = () => {
      throw new Error('full');
    };
    expect(() => saveProxyConfig(broken, DEFAULT_PROXY_CONFIG)).not.toThrow();
  });

  it('validates ports', () => {
    expect(validPort(1)).toBeTrue();
    expect(validPort(65535)).toBeTrue();
    expect(validPort(0)).toBeFalse();
    expect(validPort(1.5)).toBeFalse();
    expect(validPort(NaN)).toBeFalse();
    expect(validPort('80')).toBeFalse();
  });
});
