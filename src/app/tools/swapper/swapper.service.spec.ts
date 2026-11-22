import { TestBed } from '@angular/core/testing';
import { TauriService } from '../../core/tauri.service';
import { memoryStorage } from '../request-repeater/repeater-persistence.spec';
import { result } from './compare.spec';
import { swapReq } from './swap-parts.spec';
import { SWAPPER_KEY, SWAPPER_STORAGE } from './swapper-persistence';
import { SwapperSendRequest } from './swapper.models';
import { SwapperService } from './swapper.service';

describe('SwapperService', () => {
  let svc: SwapperService;
  let storage: Storage;
  let invoke: jasmine.Spy;

  const a = swapReq({ url: 'https://app.test/me', headers: [{ name: 'Cookie', value: 'session=alice' }] });
  const b = swapReq({ url: 'https://app.test/me', headers: [{ name: 'Cookie', value: 'session=bob' }] });

  beforeEach(() => {
    storage = memoryStorage();
    invoke = jasmine.createSpy('invoke').and.callFake((_cmd: string, args: { request: SwapperSendRequest }) =>
      Promise.resolve(args.request.headers.some((h) => h.value === 'session=bob') ? result(200, 'bob') : result(200, 'alice')),
    );
    TestBed.configureTestingModule({
      providers: [
        { provide: TauriService, useValue: { invoke } },
        { provide: SWAPPER_STORAGE, useFactory: () => storage },
      ],
    });
    svc = TestBed.inject(SwapperService);
  });

  it('needs both slots', () => {
    expect(svc.ready()).toBeFalse();
    svc.setSlot('A', a);
    expect(svc.ready()).toBeFalse();
    svc.setSlot('B', b);
    expect(svc.ready()).toBeTrue();
    expect(svc.items().map((i) => i.key)).toEqual(['path|0|0', 'cookie|session|0']);
  });

  it('fires the swapped and base requests and compares them', async () => {
    svc.setSlot('A', a);
    svc.setSlot('B', b);
    svc.toggle('cookie|session|0');
    expect(svc.swappedRequest()!.headers).toEqual([{ name: 'Cookie', value: 'session=bob' }]);
    svc.setOption('followRedirects', true);

    await svc.fire();
    expect(invoke).toHaveBeenCalledTimes(2);
    const sent = invoke.calls.allArgs().map(([cmd, args]) => [cmd, (args as { request: SwapperSendRequest }).request]);
    expect(sent.every(([cmd]) => cmd === 'swapper_send')).toBeTrue();
    expect(sent.map(([, r]) => (r as SwapperSendRequest).followRedirects)).toEqual([true, true]);
    const res = svc.results()!;
    expect(res.base.response?.body.text).toBe('alice');
    expect(res.swapped.response?.body.text).toBe('bob');
    expect(res.comparison.severity).toBe('success');
    expect(svc.running()).toBeFalse();
  });

  it('switching the base or a slot clears the checks and results', async () => {
    svc.setSlot('A', a);
    svc.setSlot('B', b);
    svc.checkDiffering();
    expect(svc.checkedCount()).toBe(1);
    await svc.fire();
    svc.setBase('B');
    expect(svc.checkedCount()).toBe(0);
    expect(svc.results()).toBeNull();
    expect(svc.baseRequest()).toBe(b);
    svc.toggle('cookie|session|0');
    expect(svc.swappedRequest()!.headers[0].value).toBe('session=alice');
    svc.clearSlot('A');
    expect(svc.ready()).toBeFalse();
    expect(svc.checkedCount()).toBe(0);
  });

  it('hides identical rows unless checked', () => {
    svc.setSlot('A', a);
    svc.setSlot('B', b);
    expect(svc.identicalCount()).toBe(1); // the path segment "me"
    expect(svc.visibleItems().map((i) => i.key)).toEqual(['cookie|session|0']);
    svc.toggle('path|0|0', true);
    expect(svc.visibleItems().length).toBe(2);
    svc.hideIdentical.set(false);
    svc.clearChecks();
    expect(svc.visibleItems().length).toBe(2);
  });

  it('shows backend errors', async () => {
    invoke.and.returnValue(Promise.reject({ kind: 'validation', message: 'Invalid header name "a b"' }));
    svc.setSlot('A', a);
    svc.setSlot('B', b);
    await svc.fire();
    expect(svc.error()).toBe('Invalid header name "a b"');
    expect(svc.results()).toBeNull();
  });

  it('saves slots, base, checks and options', () => {
    svc.setSlot('A', a);
    svc.setSlot('B', b);
    svc.setBase('B');
    svc.toggle('cookie|session|0');
    TestBed.tick();
    const saved = JSON.parse(storage.getItem(SWAPPER_KEY)!);
    expect(saved.slots.A.headers).toEqual(a.headers);
    expect(saved.base).toBe('B');
    expect(saved.checked).toEqual(['cookie|session|0']);
  });
});
