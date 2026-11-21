import { TestBed } from '@angular/core/testing';
import { provideNoopAnimations } from '@angular/platform-browser/animations';
import { provideRouter } from '@angular/router';
import { providePrimeNG } from 'primeng/config';
import { AppComponent } from './app.component';
import { SettingsService } from './core/settings/settings.service';
import { SIDEBAR_VISIBLE_KEY } from './layout/sidebar-state';

describe('AppComponent sidebar', () => {
  beforeEach(async () => {
    localStorage.removeItem(SIDEBAR_VISIBLE_KEY);
    await TestBed.configureTestingModule({
      imports: [AppComponent],
      providers: [
        provideRouter([]),
        provideNoopAnimations(),
        providePrimeNG(),
        { provide: SettingsService, useValue: { load: () => Promise.resolve() } },
      ],
    }).compileComponents();
  });

  function sidebarDisplayed(el: HTMLElement): boolean {
    return getComputedStyle(el.querySelector('app-sidebar')!).display !== 'none';
  }

  it('starts with the sidebar hidden and a show button', () => {
    const fixture = TestBed.createComponent(AppComponent);
    fixture.detectChanges();
    const el: HTMLElement = fixture.nativeElement;
    expect(sidebarDisplayed(el)).toBeFalse();
    expect(el.querySelector('[data-testid="show-sidebar"]')).not.toBeNull();
  });

  it('shows the sidebar from the button and hides it again from the sidebar', () => {
    const fixture = TestBed.createComponent(AppComponent);
    fixture.detectChanges();
    const el: HTMLElement = fixture.nativeElement;

    (el.querySelector('[data-testid="show-sidebar"] button') as HTMLButtonElement).click();
    fixture.detectChanges();
    expect(sidebarDisplayed(el)).toBeTrue();
    expect(el.querySelector('[data-testid="show-sidebar"]')).toBeNull();

    (el.querySelector('[data-testid="hide-sidebar"] button') as HTMLButtonElement).click();
    fixture.detectChanges();
    expect(sidebarDisplayed(el)).toBeFalse();
  });

  afterEach(() => localStorage.removeItem(SIDEBAR_VISIBLE_KEY));

  it('saves the visibility and restores it on the next start', () => {
    const first = TestBed.createComponent(AppComponent);
    first.detectChanges();
    first.componentInstance.sidebarVisible.set(true);
    first.detectChanges();
    expect(localStorage.getItem(SIDEBAR_VISIBLE_KEY)).toBe('true');
    first.destroy();

    const second = TestBed.createComponent(AppComponent);
    second.detectChanges();
    expect(second.componentInstance.sidebarVisible()).toBeTrue();
    expect(sidebarDisplayed(second.nativeElement)).toBeTrue();
  });

  it('keeps the sidebar search text while hidden', () => {
    const fixture = TestBed.createComponent(AppComponent);
    fixture.componentInstance.sidebarVisible.set(true);
    fixture.detectChanges();
    const input = fixture.nativeElement.querySelector('[data-testid="tool-search"]') as HTMLInputElement;
    input.value = 'repeat';
    input.dispatchEvent(new Event('input'));
    fixture.componentInstance.sidebarVisible.set(false);
    fixture.detectChanges();
    fixture.componentInstance.sidebarVisible.set(true);
    fixture.detectChanges();
    expect((fixture.nativeElement.querySelector('[data-testid="tool-search"]') as HTMLInputElement).value).toBe('repeat');
  });
});
