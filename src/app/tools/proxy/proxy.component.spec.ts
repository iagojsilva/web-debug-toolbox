import { TestBed } from '@angular/core/testing';
import { MenuItem } from 'primeng/api';
import { TauriService } from '../../core/tauri.service';
import { memoryStorage } from '../request-repeater/repeater-persistence.spec';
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
      ],
    });
    component = TestBed.createComponent(ProxyComponent).componentInstance;
  });

  const labels = (items: MenuItem[]) => items.filter((i) => !i.separator).map((i) => i.label);

  it('offers the host, its subdomains and copying the URL', () => {
    const entry = newEntry(1, req(1, 'https://api.example.com:8443/x'));
    const items = component.contextItems(entry);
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
    let items = component.contextItems(newEntry(1, req(1, 'https://api.example.com/')));
    expect(items[1].disabled).toBeFalse(); // example.com itself is missing
    component.svc.addToScope('example.com');
    items = component.contextItems(newEntry(1, req(1, 'https://api.example.com/')));
    expect(items[1].disabled).toBeTrue();
    const remove = items.find((i) => i.label === 'Remove *.example.com from scope')!;
    remove.command!({});
    expect(component.svc.scope()).toEqual(['example.com']);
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
