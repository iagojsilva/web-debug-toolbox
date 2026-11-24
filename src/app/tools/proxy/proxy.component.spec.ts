import { TestBed } from '@angular/core/testing';
import { Router, provideRouter } from '@angular/router';
import { MenuItem } from 'primeng/api';
import { TauriService } from '../../core/tauri.service';
import { memoryStorage } from '../request-repeater/repeater-persistence.spec';
import { REPEATER_STORAGE } from '../request-repeater/repeater-persistence';
import { RequestRepeaterService } from '../request-repeater/request-repeater.service';
import { SWAPPER_STORAGE } from '../swapper/swapper-persistence';
import { SwapperService } from '../swapper/swapper.service';
import { PROXY_STORAGE } from './proxy-config';
import { newEntry } from './proxy-history';
import { req } from './proxy-history.spec';
import { ProxyComponent } from './proxy.component';

describe('ProxyComponent context menu', () => {
  let component: ProxyComponent;
  let invoke: jasmine.Spy;

  beforeEach(() => {
    invoke = jasmine.createSpy('invoke').and.callFake((cmd: string, args?: Record<string, unknown>) =>
      Promise.resolve(
        cmd === 'proxy_set_scope' ? args!['scope'] : { running: false, port: null, caCertPath: null },
      ),
    );
    TestBed.configureTestingModule({
      imports: [ProxyComponent],
      providers: [
        { provide: TauriService, useValue: { invoke, createChannel: () => ({}) } },
        { provide: PROXY_STORAGE, useFactory: () => memoryStorage() },
        { provide: REPEATER_STORAGE, useFactory: () => memoryStorage() },
        { provide: SWAPPER_STORAGE, useFactory: () => memoryStorage() },
        provideRouter([]),
      ],
    });
    component = TestBed.createComponent(ProxyComponent).componentInstance;
  });

  const labels = (items: MenuItem[]) => items.filter((i) => !i.separator).map((i) => i.label);

  const item = (items: MenuItem[], label: string) => items.find((i) => i.label === label)!;

  it('offers the host, its subdomains and copying the URL', () => {
    const entry = newEntry(1, req(1, 'https://api.example.com:8443/x'));
    const items = component.contextItems(entry).slice(4); // after the "Send to…" items
    expect(labels(component.contextItems(entry)).slice(0, 3)).toEqual([
      'Send to Repeater',
      'Send to Swapper as A',
      'Send to Swapper as B',
    ]);
    expect(labels(items)).toEqual([
      'Add api.example.com to scope',
      'Add example.com and subdomains to scope',
      'Copy URL',
    ]);

    items[0].command!({});
    expect(component.svc.scope()).toEqual(['api.example.com']);
    expect(invoke).toHaveBeenCalledWith('proxy_set_scope', { scope: ['api.example.com'] });

    items[1].command!({});
    expect(component.svc.scope()).toEqual(['api.example.com', 'example.com', '*.example.com']);
  });

  it('disables what is already in scope and offers removing matching patterns', () => {
    component.svc.addToScope('*.example.com');
    const subs = 'Add example.com and subdomains to scope';
    let items = component.contextItems(newEntry(1, req(1, 'https://api.example.com/')));
    expect(item(items, subs).disabled).toBeFalse(); // example.com itself is missing
    component.svc.addToScope('example.com');
    items = component.contextItems(newEntry(1, req(1, 'https://api.example.com/')));
    expect(item(items, subs).disabled).toBeTrue();
    const remove = items.find((i) => i.label === 'Remove *.example.com from scope')!;
    remove.command!({});
    expect(component.svc.scope()).toEqual(['example.com']);
  });

  it('sends a request to the repeater and opens it', () => {
    const router = TestBed.inject(Router);
    spyOn(router, 'navigate').and.resolveTo(true);
    const repeater = TestBed.inject(RequestRepeaterService);
    const entry = newEntry(1, req(1, 'https://api.example.com/v1/me', 'DELETE'));

    item(component.contextItems(entry), 'Send to Repeater').command!({});
    expect(repeater.template()).toBe('https://api.example.com/v1/me');
    expect(repeater.method()).toBe('DELETE');
    expect(repeater.headers().map((h) => h.name)).toEqual(['Accept']);
    expect(repeater.importNotice()?.text).toBe('Loaded DELETE https://api.example.com/v1/me from the Proxy.');
    expect(router.navigate).toHaveBeenCalledWith(['/tools/request-repeater']);
  });

  it('sends requests to the Swapper slots and stays on the Proxy', () => {
    const router = TestBed.inject(Router);
    spyOn(router, 'navigate').and.resolveTo(true);
    const swapper = TestBed.inject(SwapperService);
    const a = newEntry(1, req(1, 'https://api.example.com/me'));
    item(component.contextItems(a), 'Send to Swapper as A').command!({});
    expect(swapper.slots().A?.url).toBe('https://api.example.com/me');
    expect(component.swapperNotice()).toContain('Send to Swapper as B');
    expect(router.navigate).not.toHaveBeenCalled();

    // A filled slot is labelled as being replaced.
    expect(labels(component.contextItems(a))).toContain('Send to Swapper as A (replace)');
    item(component.contextItems(a), 'Send to Swapper as B').command!({});
    expect(component.swapperNotice()).toContain('Both slots are filled');
    component.openSwapper();
    expect(router.navigate).toHaveBeenCalledWith(['/tools/swapper']);
  });

  it('does not overwrite the repeater while it runs', () => {
    const router = TestBed.inject(Router);
    spyOn(router, 'navigate');
    const repeater = TestBed.inject(RequestRepeaterService);
    repeater.running.set(true);
    component.sendToRepeater(newEntry(1, req(1)));
    expect(component.svc.error()).toContain('Request Repeater is running');
    expect(router.navigate).not.toHaveBeenCalled();
  });

  it('adds typed patterns on Enter and keeps invalid input', () => {
    component.scopeInput.set('https://shop.test/cart');
    component.addScopeInput();
    expect(component.svc.scope()).toEqual(['shop.test']);
    expect(component.scopeInput()).toBe('');

    component.scopeInput.set('bad host');
    component.addScopeInput();
    expect(component.scopeInput()).toBe('bad host');
  });
});

describe('ProxyComponent history table', () => {
  beforeEach(() => {
    TestBed.configureTestingModule({
      imports: [ProxyComponent],
      providers: [
        {
          provide: TauriService,
          useValue: {
            invoke: () => Promise.resolve({ running: false, port: null, caCertPath: null }),
            createChannel: () => ({}),
          },
        },
        { provide: PROXY_STORAGE, useFactory: () => memoryStorage() },
        { provide: REPEATER_STORAGE, useFactory: () => memoryStorage() },
        { provide: SWAPPER_STORAGE, useFactory: () => memoryStorage() },
        provideRouter([]),
      ],
    });
  });

  const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

  async function renderHistory(count: number) {
    const fixture = TestBed.createComponent(ProxyComponent);
    const host = fixture.nativeElement as HTMLElement;
    host.style.cssText = 'display:block;height:700px;width:1200px';
    document.body.appendChild(host);
    const svc = fixture.componentInstance.svc;
    const add = (id: number) => svc.onEvent({ type: 'request', request: req(id) });
    const render = async () => {
      fixture.detectChanges();
      await wait(50);
      fixture.detectChanges();
    };
    for (let i = 1; i <= count; i++) add(i);
    await render();
    const scroller = host.querySelector<HTMLElement>('.p-virtualscroller')!;
    const scrollTo = async (top: number) => {
      scroller.scrollTop = top;
      scroller.dispatchEvent(new Event('scroll'));
      await render();
    };
    const keys = () => [...host.querySelectorAll('tbody tr')].map((r) => r.querySelector('td')!.textContent!.trim());
    const cleanup = () => {
      fixture.destroy();
      host.remove();
    };
    return { fixture, svc, add, render, scroller, scrollTo, keys, cleanup };
  }

  it('shows the newest request first, with its time', async () => {
    const t = await renderHistory(3);
    try {
      expect(t.keys()).toEqual(['3', '2', '1']);
      expect(t.fixture.nativeElement.querySelector('tbody td.col-clock').textContent.trim()).toMatch(/^\d\d:\d\d:\d\d$/);
      const headers = [...t.fixture.nativeElement.querySelectorAll('thead th')].map((th: Element) => th.textContent!.trim());
      expect(headers).toEqual(['#', 'Time', 'Method', 'Host', 'Path', 'Status', 'Duration']);

      t.fixture.nativeElement.querySelector('[data-testid=sort-toggle]').click();
      await t.render();
      expect(t.keys()).toEqual(['1', '2', '3']);
    } finally {
      t.cleanup();
    }
  });

  it('keeps the rows in view when new requests arrive above them', async () => {
    const t = await renderHistory(300);
    try {
      expect(t.scroller).withContext('virtual scroller').not.toBeNull();
      await t.scrollTo(2000);
      expect(t.scroller.scrollTop).toBe(2000);

      t.add(301);
      t.add(302);
      await t.render();
      expect(t.scroller.scrollTop).toBe(2000 + 2 * t.fixture.componentInstance.virtualScrollItemSize);
    } finally {
      t.cleanup();
    }
  });

  it('follows new requests when scrolled to the top', async () => {
    const t = await renderHistory(300);
    try {
      t.add(301);
      await t.render();
      expect(t.scroller.scrollTop).toBe(0);
      expect(t.keys()[0]).toBe('301');
    } finally {
      t.cleanup();
    }
  });

  it('keeps the scroll position oldest first, where requests arrive at the bottom', async () => {
    const t = await renderHistory(300);
    try {
      t.svc.newestFirst.set(false);
      await t.render();
      await t.scrollTo(2000);
      t.add(301);
      t.add(302);
      await t.render();
      expect(t.scroller.scrollTop).toBe(2000);
    } finally {
      t.cleanup();
    }
  });

  it('puts the Clear button right above the Duration column', async () => {
    const t = await renderHistory(5);
    try {
      const host = t.fixture.nativeElement as HTMLElement;
      const right = (sel: string) => Math.round(host.querySelector(sel)!.getBoundingClientRect().right);
      const pane = host.querySelector<HTMLElement>('.table-pane')!;
      // Scrolled fully right, the Duration column is in view: the edges line up.
      t.scroller.scrollLeft = 100_000;
      t.scroller.dispatchEvent(new Event('scroll'));
      await t.render();
      expect(Math.abs(right('[data-testid=proxy-clear] button') - right('th.col-duration'))).toBeLessThanOrEqual(1);
      // Scrolled left, the column is out of view: the button stays at the pane's edge.
      t.scroller.scrollLeft = 0;
      t.scroller.dispatchEvent(new Event('scroll'));
      await t.render();
      if (right('th.col-duration') > right('.table-pane')) {
        expect(right('[data-testid=proxy-clear] button')).toBe(Math.round(pane.getBoundingClientRect().right));
      }
    } finally {
      t.cleanup();
    }
  });
});
