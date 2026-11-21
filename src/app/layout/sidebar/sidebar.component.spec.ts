import { TestBed } from '@angular/core/testing';
import { By } from '@angular/platform-browser';
import { provideNoopAnimations } from '@angular/platform-browser/animations';
import { provideRouter } from '@angular/router';
import { providePrimeNG } from 'primeng/config';
import { TOOLS } from '../../core/tool-registry';
import { SidebarComponent, filterTools } from './sidebar.component';

const SAMPLE = [
  { id: 'request-repeater', name: 'Request Repeater', description: 'Send GET requests', keywords: ['http', 'fuzz'] },
  { id: 'jwt-decoder', name: 'JWT Decoder', description: 'Decode JSON Web Tokens', keywords: ['token', 'auth'] },
  { id: 'base64', name: 'Base64', description: 'Encode and decode', keywords: ['encoding'] },
];

describe('filterTools', () => {
  it('returns all tools in registry order for an empty query', () => {
    expect(filterTools(SAMPLE, '').map((t) => t.id)).toEqual(['request-repeater', 'jwt-decoder', 'base64']);
    expect(filterTools(SAMPLE, '   ').length).toBe(3);
  });

  it('matches the name case-insensitively', () => {
    expect(filterTools(SAMPLE, 'jWt').map((t) => t.id)).toEqual(['jwt-decoder']);
  });

  it('matches the description', () => {
    expect(filterTools(SAMPLE, 'web tokens').map((t) => t.id)).toEqual(['jwt-decoder']);
  });

  it('matches keywords', () => {
    expect(filterTools(SAMPLE, 'FUZZ').map((t) => t.id)).toEqual(['request-repeater']);
  });

  it('matches several tools, keeping registry order', () => {
    expect(filterTools(SAMPLE, 'decode').map((t) => t.id)).toEqual(['jwt-decoder', 'base64']);
  });

  it('returns nothing when no tool matches', () => {
    expect(filterTools(SAMPLE, 'zzz')).toEqual([]);
  });
});

describe('SidebarComponent', () => {
  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [SidebarComponent],
      providers: [provideRouter([]), provideNoopAnimations(), providePrimeNG()],
    }).compileComponents();
  });

  it('lists every registered tool and the settings link', () => {
    const fixture = TestBed.createComponent(SidebarComponent);
    fixture.detectChanges();
    const links = fixture.debugElement.queryAll(By.css('[data-testid="tool-link"]'));
    expect(links.length).toBe(TOOLS.length);
    expect(links[0].nativeElement.textContent).toContain(TOOLS[0].name);
    expect(fixture.nativeElement.textContent).toContain('Settings');
  });

  it('filters the list when the query changes', () => {
    const fixture = TestBed.createComponent(SidebarComponent);
    fixture.componentInstance.query.set('definitely-not-a-tool');
    fixture.detectChanges();
    expect(fixture.debugElement.queryAll(By.css('[data-testid="tool-link"]')).length).toBe(0);
    expect(fixture.nativeElement.textContent).toContain('No tools match');

    fixture.componentInstance.query.set('repeat');
    fixture.detectChanges();
    expect(fixture.debugElement.queryAll(By.css('[data-testid="tool-link"]')).length).toBe(1);
  });

  it('emits hide when the hide button is clicked', () => {
    const fixture = TestBed.createComponent(SidebarComponent);
    fixture.detectChanges();
    let hidden = 0;
    fixture.componentInstance.hide.subscribe(() => hidden++);
    fixture.nativeElement.querySelector('[data-testid="hide-sidebar"] button').click();
    expect(hidden).toBe(1);
  });

  it('toggles the theme from the bottom button', () => {
    const fixture = TestBed.createComponent(SidebarComponent);
    fixture.detectChanges();
    const theme = fixture.componentInstance.theme;
    const before = theme.dark();
    fixture.nativeElement.querySelector('[data-testid="theme-toggle"] button').click();
    expect(theme.dark()).toBe(!before);
    theme.mode.set('light');
  });
});
