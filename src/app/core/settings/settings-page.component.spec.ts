import { ComponentFixture, TestBed } from '@angular/core/testing';
import { By } from '@angular/platform-browser';
import { provideNoopAnimations } from '@angular/platform-browser/animations';
import { MessageService } from 'primeng/api';
import { providePrimeNG } from 'primeng/config';
import { TauriService } from '../tauri.service';
import { SettingsPageComponent } from './settings-page.component';
import { AppSettings } from './settings.models';
import { SettingsService } from './settings.service';

describe('SettingsPageComponent', () => {
  let fixture: ComponentFixture<SettingsPageComponent>;
  let component: SettingsPageComponent;
  let invoke: jasmine.Spy;
  let messages: MessageService;
  let addSpy: jasmine.Spy;

  beforeEach(async () => {
    invoke = jasmine.createSpy('invoke').and.callFake((cmd: string, args?: { settings: AppSettings }) => {
      if (cmd === 'settings_set' && args) {
        return Promise.resolve(args.settings);
      }
      if (cmd === 'settings_get') {
        return Promise.resolve({ proxy: { enabled: false, url: 'http://127.0.0.1:8080' } });
      }
      return Promise.reject({ kind: 'internal', message: 'unexpected' });
    });

    await TestBed.configureTestingModule({
      imports: [SettingsPageComponent],
      providers: [
        provideNoopAnimations(),
        providePrimeNG(),
        { provide: TauriService, useValue: { invoke, createChannel: jasmine.createSpy('createChannel') } },
      ],
    }).compileComponents();

    fixture = TestBed.createComponent(SettingsPageComponent);
    component = fixture.componentInstance;
    // MessageService is provided by the component itself.
    messages = fixture.debugElement.injector.get(MessageService);
    addSpy = spyOn(messages, 'add').and.callThrough();
    fixture.detectChanges();
    await fixture.whenStable();
  });

  /** Lets the async save chain (several awaited promises) finish: a macrotask runs after all microtasks. */
  async function settle(): Promise<void> {
    await fixture.whenStable();
    await new Promise<void>((resolve) => setTimeout(resolve));
    await fixture.whenStable();
  }

  function saveButton(): HTMLButtonElement {
    return fixture.debugElement.query(By.css('[data-testid="save-button"] button')).nativeElement;
  }

  it('starts from the saved settings', () => {
    expect(component.enabled()).toBeFalse();
    expect(component.url()).toBe('http://127.0.0.1:8080');
    expect(component.dirty()).toBeFalse();
  });

  it('saves the draft through settings_set and shows a success toast', async () => {
    component.enabled.set(true);
    component.url.set('http://127.0.0.1:8081');
    fixture.detectChanges();
    expect(component.dirty()).toBeTrue();
    expect(saveButton().disabled).toBeFalse();

    saveButton().click();
    await settle();
    fixture.detectChanges();

    expect(invoke).toHaveBeenCalledWith('settings_set', {
      settings: { proxy: { enabled: true, url: 'http://127.0.0.1:8081' } },
    });
    const saved = TestBed.inject(SettingsService).settings();
    expect(saved).toEqual({ proxy: { enabled: true, url: 'http://127.0.0.1:8081' } });
    expect(component.dirty()).toBeFalse();
    expect(addSpy).toHaveBeenCalledWith(jasmine.objectContaining({ severity: 'success' }));
  });

  it('shows backend errors in an error toast and keeps the draft', async () => {
    invoke.and.callFake(() => Promise.reject({ kind: 'validation', message: 'proxy url must include a port' }));
    component.enabled.set(true);
    component.url.set('http://127.0.0.1:9000');

    await component.save();

    expect(addSpy).toHaveBeenCalledWith(
      jasmine.objectContaining({ severity: 'error', detail: 'proxy url must include a port' }),
    );
    expect(component.url()).toBe('http://127.0.0.1:9000');
    expect(TestBed.inject(SettingsService).settings().proxy.enabled).toBeFalse();
    expect(component.saving()).toBeFalse();
  });

  it('validates the URL client-side and blocks saving', async () => {
    component.enabled.set(true);
    component.url.set('not a url');
    fixture.detectChanges();
    expect(component.urlError()).not.toBeNull();
    expect(fixture.debugElement.query(By.css('[data-testid="proxy-url-error"]'))).not.toBeNull();
    expect(saveButton().disabled).toBeTrue();

    component.url.set('ftp://127.0.0.1:21');
    expect(component.urlError()).toContain('http');

    component.url.set('http://127.0.0.1');
    expect(component.urlError()).toContain('port');

    await component.save();
    expect(invoke).not.toHaveBeenCalledWith('settings_set', jasmine.anything());
  });

  it('does not validate the URL while the proxy is disabled', () => {
    component.enabled.set(false);
    component.url.set('garbage');
    expect(component.urlError()).toBeNull();
    expect(component.canSave()).toBeTrue();
  });

  it('reset reverts to the last saved value', () => {
    component.enabled.set(true);
    component.url.set('http://10.0.0.1:3128');
    component.reset();
    expect(component.enabled()).toBeFalse();
    expect(component.url()).toBe('http://127.0.0.1:8080');
  });
});
