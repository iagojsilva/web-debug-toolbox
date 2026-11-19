import { validateProxy } from './settings.models';

describe('validateProxy', () => {
  it('accepts anything while disabled', () => {
    expect(validateProxy({ enabled: false, url: '' })).toBeNull();
    expect(validateProxy({ enabled: false, url: 'nope' })).toBeNull();
  });

  it('accepts http/https URLs with a host and a port', () => {
    expect(validateProxy({ enabled: true, url: 'http://127.0.0.1:8080' })).toBeNull();
    expect(validateProxy({ enabled: true, url: 'https://proxy.local:3128' })).toBeNull();
    expect(validateProxy({ enabled: true, url: 'http://[::1]:8080' })).toBeNull();
    // default port written explicitly is still an explicit port
    expect(validateProxy({ enabled: true, url: 'http://127.0.0.1:80' })).toBeNull();
  });

  it('rejects empty, unparsable, non-http or port-less URLs', () => {
    expect(validateProxy({ enabled: true, url: '' })).not.toBeNull();
    expect(validateProxy({ enabled: true, url: 'localhost' })).not.toBeNull();
    expect(validateProxy({ enabled: true, url: 'socks5://127.0.0.1:1080' })).not.toBeNull();
    expect(validateProxy({ enabled: true, url: 'http://127.0.0.1' })).not.toBeNull();
  });
});
