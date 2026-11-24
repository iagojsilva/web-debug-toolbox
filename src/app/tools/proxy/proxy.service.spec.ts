import { TestBed } from '@angular/core/testing';
import { TauriService } from '../../core/tauri.service';
import { memoryStorage } from '../request-repeater/repeater-persistence.spec';
import { PROXY_CONFIG_KEY, PROXY_STORAGE } from './proxy-config';
import { req, resp } from './proxy-history.spec';
import { ProxyEvent, ProxyStatus } from './proxy.models';
import { ProxyService } from './proxy.service';

describe('ProxyService', () => {
  let invoke: jasmine.Spy;
  let storage: Storage;
  let onMessage: ((e: ProxyEvent) => void) | undefined;
  let backendStatus: ProxyStatus;

  const running = (port = 8888): ProxyStatus => ({ running: true, port, caCertPath: '/cfg/proxy-ca.pem' });

  function create(): ProxyService {
    TestBed.configureTestingModule({
      providers: [
        {
          provide: TauriService,
          useValue: {
            invoke,
            createChannel: (cb: (e: ProxyEvent) => void) => {
              onMessage = cb;
              return { id: 'channel' };
            },
          },
        },
        { provide: PROXY_STORAGE, useFactory: () => storage },
      ],
    });
    return TestBed.inject(ProxyService);
  }

  async function settle(): Promise<void> {
    for (let i = 0; i < 5; i++) await Promise.resolve();
  }

  beforeEach(() => {
    onMessage = undefined;
    storage = memoryStorage();
    backendStatus = { running: false, port: null, caCertPath: null };
    invoke = jasmine.createSpy('invoke').and.callFake((cmd: string, args?: Record<string, unknown>) => {
      switch (cmd) {
        case 'proxy_status':
        case 'proxy_attach':
          return Promise.resolve(backendStatus);
        case 'proxy_start':
          backendStatus = running((args!['config'] as { port: number }).port);
          return Promise.resolve(backendStatus);
        case 'proxy_stop':
          backendStatus = { running: false, port: null, caCertPath: '/cfg/proxy-ca.pem' };
          return Promise.resolve(backendStatus);
        case 'proxy_open_browser':
          return Promise.resolve('chromium');
        case 'proxy_set_scope':
          return Promise.resolve(args!['scope']);
        default:
          return Promise.reject({ kind: 'internal', message: `unexpected ${cmd}` });
      }
    });
  });

  it('starts with the saved config and records events', async () => {
    storage.setItem(PROXY_CONFIG_KEY, JSON.stringify({ port: 9001, acceptInvalidCerts: true, scope: ['a.test'] }));
    const svc = create();
    await svc.start();
    expect(invoke).toHaveBeenCalledWith('proxy_start', {
      config: { port: 9001, acceptInvalidCerts: true, scope: ['a.test'] },
      onEvent: { id: 'channel' },
    });
    expect(svc.running()).toBeTrue();
    expect(svc.status().port).toBe(9001);

    onMessage!({ type: 'request', request: req(1) });
    onMessage!({ type: 'response', id: 1, response: resp(200) });
    expect(svc.entries().length).toBe(1);
    expect(svc.entries()[0].response?.status).toBe(200);
  });

  it('shows start errors and stays stopped', async () => {
    invoke.and.callFake((cmd: string) =>
      cmd === 'proxy_start'
        ? Promise.reject({ kind: 'validation', message: 'Port 8888 is already in use' })
        : Promise.resolve(backendStatus),
    );
    const svc = create();
    await svc.start();
    expect(svc.error()).toBe('Port 8888 is already in use');
    expect(svc.running()).toBeFalse();
    expect(svc.busy()).toBeFalse();
  });

  it('does not start with an invalid port, and saves config changes', async () => {
    const svc = create();
    svc.setPort(null);
    expect(svc.portError()).not.toBeNull();
    await svc.start();
    expect(invoke).not.toHaveBeenCalledWith('proxy_start', jasmine.anything());

    svc.setPort(8081);
    svc.setAcceptInvalidCerts(true);
    TestBed.tick();
    expect(JSON.parse(storage.getItem(PROXY_CONFIG_KEY)!)).toEqual({ port: 8081, acceptInvalidCerts: true, scope: [] });
  });

  it('stops, and keeps the history across a restart', async () => {
    const svc = create();
    await svc.start();
    onMessage!({ type: 'request', request: req(1) });
    await svc.stop();
    expect(svc.running()).toBeFalse();
    expect(svc.status().caCertPath).toBe('/cfg/proxy-ca.pem');

    await svc.start();
    onMessage!({ type: 'request', request: req(1) });
    onMessage!({ type: 'response', id: 1, response: resp(204) });
    expect(svc.entries().map((e) => e.state)).toEqual(['failed', 'done']);
  });

  it('ignores events arriving after stop and fails the pending requests', async () => {
    const svc = create();
    await svc.start();
    const stale = onMessage!;
    stale({ type: 'request', request: req(1) });
    await svc.stop();
    expect(svc.entries()[0].state).toBe('failed');
    expect(svc.entries()[0].error).toContain('Proxy stopped');

    stale({ type: 'request', request: req(2) });
    stale({ type: 'response', id: 1, response: resp(200) });
    expect(svc.entries().length).toBe(1);
    expect(svc.entries()[0].state).toBe('failed');
  });

  it('reattaches to a proxy that is already running (webview reload)', async () => {
    backendStatus = running(8888);
    const svc = create();
    await settle();
    expect(invoke).toHaveBeenCalledWith('proxy_attach', { onEvent: { id: 'channel' } });
    expect(svc.running()).toBeTrue();
    onMessage!({ type: 'request', request: req(5) });
    expect(svc.entries()[0].id).toBe(5);
  });

  it('filters, selects and clears', async () => {
    const svc = create();
    await svc.start();
    onMessage!({ type: 'request', request: req(1, 'https://a.test/x') });
    onMessage!({ type: 'request', request: req(2, 'https://b.test/y', 'POST') });
    expect(svc.visibleEntries().map((e) => e.id)).toEqual([2, 1]); // newest first
    svc.newestFirst.set(false);
    expect(svc.visibleEntries().map((e) => e.id)).toEqual([1, 2]);
    expect(svc.entries().map((e) => e.id)).toEqual([1, 2]); // storage order is unchanged
    svc.filter.set('post');
    expect(svc.visibleEntries().map((e) => e.id)).toEqual([2]);

    svc.selectedKey.set(2);
    expect(svc.selected()?.request.url).toBe('https://b.test/y');
    svc.clear();
    expect(svc.entries()).toEqual([]);
    expect(svc.selected()).toBeNull();

    // Keys keep growing after a clear.
    onMessage!({ type: 'request', request: req(3) });
    expect(svc.entries()[0].key).toBe(3);
  });

  it('adds, removes and clears scope hosts, applying them to the backend', async () => {
    const svc = create();
    await svc.start();
    onMessage!({ type: 'request', request: req(1, 'https://a.test/x') });
    onMessage!({ type: 'request', request: req(2, 'https://api.b.test:8443/y') });

    expect(svc.addToScope('https://A.test/path')).toBeTrue();
    expect(svc.scope()).toEqual(['a.test']);
    expect(invoke).toHaveBeenCalledWith('proxy_set_scope', { scope: ['a.test'] });
    // Earlier out-of-scope entries are hidden, not deleted.
    expect(svc.visibleEntries().map((e) => e.id)).toEqual([1]);
    expect(svc.outOfScopeCount()).toBe(1);

    expect(svc.addToScope('*.b.test')).toBeTrue();
    expect(svc.addToScope('a.test')).toBeTrue(); // already there
    expect(svc.scope()).toEqual(['a.test', '*.b.test']);
    expect(svc.visibleEntries().length).toBe(2);

    svc.removeFromScope('a.test');
    expect(svc.visibleEntries().map((e) => e.id)).toEqual([2]);
    TestBed.tick();
    expect(JSON.parse(storage.getItem(PROXY_CONFIG_KEY)!).scope).toEqual(['*.b.test']);

    svc.clearScope();
    expect(invoke).toHaveBeenCalledWith('proxy_set_scope', { scope: [] });
    expect(svc.entries().length).toBe(2);
    expect(svc.outOfScopeCount()).toBe(0);
  });

  it('rejects invalid scope patterns', () => {
    const svc = create();
    expect(svc.addToScope('not a host')).toBeFalse();
    expect(svc.error()).toContain('not a host name');
    expect(svc.scope()).toEqual([]);
  });

  it('reports the browser that was opened, or why not', async () => {
    const svc = create();
    await svc.start();
    await svc.openBrowser();
    expect(svc.browserNotice()).toContain('chromium');

    invoke.and.callFake(() => Promise.reject({ kind: 'validation', message: 'No Chromium-based browser found' }));
    await svc.openBrowser();
    expect(svc.error()).toContain('No Chromium-based browser');
  });
});
