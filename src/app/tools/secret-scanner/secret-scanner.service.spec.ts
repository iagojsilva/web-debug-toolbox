import { TestBed } from '@angular/core/testing';
import { TauriService } from '../../core/tauri.service';
import { memoryStorage } from '../request-repeater/repeater-persistence.spec';
import { RECENT_PATHS_KEY, SECRET_SCANNER_STORAGE } from './secret-scanner-persistence';
import { ScanResult } from './secret-scanner.models';
import { SecretScannerService } from './secret-scanner.service';

function scanResult(overrides: Partial<ScanResult> = {}): ScanResult {
  return {
    root: '/home/me/app',
    filesScanned: 10,
    filesSkipped: 2,
    findings: [
      { category: 'secret', rule: 'AWS Access Key ID', file: '.env', line: 1, column: 20, preview: 'AKIA…9PQR', length: 20, confidence: 'high' },
      {
        category: 'secret',
        rule: 'High-entropy string near "token"',
        file: 'src/a.ts',
        line: 3,
        column: 15,
        preview: 'aZ3k…S0tY',
        length: 32,
        confidence: 'medium',
      },
      { category: 'certificate', rule: 'Certificate file', file: 'assets/cacert.pem', line: 1, column: 1, preview: 'cacert.pem', length: 0, confidence: 'low' },
      { category: 'deepLink', rule: 'Deep link scheme', file: 'AndroidManifest.xml', line: 42, column: 30, preview: 'bbapp', length: 0, confidence: 'low' },
    ],
    truncated: false,
    ...overrides,
  };
}

describe('SecretScannerService', () => {
  let svc: SecretScannerService;
  let invoke: jasmine.Spy;
  let storage: Storage;

  beforeEach(() => {
    invoke = jasmine.createSpy('invoke');
    storage = memoryStorage();
    TestBed.configureTestingModule({
      providers: [
        { provide: TauriService, useValue: { invoke } },
        { provide: SECRET_SCANNER_STORAGE, useFactory: () => storage },
      ],
    });
    svc = TestBed.inject(SecretScannerService);
  });

  it('scans the given folder and exposes the result and counts', async () => {
    invoke.and.resolveTo(scanResult());
    svc.path.set('  ~/app  ');

    await svc.scan();

    expect(invoke).toHaveBeenCalledWith('secret_scanner_scan', { path: '~/app' });
    expect(svc.result()?.filesScanned).toBe(10);
    expect(svc.findings().length).toBe(4);
    expect(svc.secretCount()).toBe(2);
    expect(svc.certificateCount()).toBe(1);
    expect(svc.deepLinkCount()).toBe(1);
    expect(svc.scanning()).toBeFalse();
    expect(svc.error()).toBeNull();
  });

  it('does not call the backend for an empty path', async () => {
    svc.path.set('   ');
    await svc.scan();
    expect(invoke).not.toHaveBeenCalled();
  });

  it('surfaces a backend error and clears any previous result', async () => {
    invoke.and.resolveTo(scanResult());
    svc.path.set('~/app');
    await svc.scan();
    expect(svc.result()).not.toBeNull();

    invoke.and.rejectWith({ kind: 'validation', message: 'not a folder' });
    await svc.scan();

    expect(svc.error()).toBe('not a folder');
    expect(svc.result()).toBeNull();
    expect(svc.scanning()).toBeFalse();
  });

  it('records the scanned folder as a recent path (most recent first)', async () => {
    invoke.and.resolveTo(scanResult());
    svc.path.set('~/app');
    await svc.scan();
    svc.path.set('~/other');
    await svc.scan();

    expect(svc.recentPaths()).toEqual(['~/other', '~/app']);
    // Persisted to storage, so it survives a restart.
    expect(JSON.parse(storage.getItem(RECENT_PATHS_KEY)!)).toEqual(['~/other', '~/app']);
  });

  it('does not record a recent path when the scan fails', async () => {
    invoke.and.rejectWith({ kind: 'validation', message: 'nope' });
    svc.path.set('~/bad');
    await svc.scan();
    expect(svc.recentPaths()).toEqual([]);
  });

  it('usePath prefills the input without scanning', () => {
    svc.usePath('~/saved');
    expect(svc.path()).toBe('~/saved');
    expect(invoke).not.toHaveBeenCalled();
  });

  it('toggleFilter filters visible findings and toggles off', async () => {
    invoke.and.resolveTo(scanResult());
    svc.path.set('~/app');
    await svc.scan();

    expect(svc.visibleFindings().length).toBe(4);
    svc.toggleFilter('secret');
    expect(svc.filter()).toBe('secret');
    expect(svc.visibleFindings().every((f) => f.category === 'secret')).toBeTrue();
    expect(svc.visibleFindings().length).toBe(2);
    // Clicking the active category again clears the filter.
    svc.toggleFilter('secret');
    expect(svc.filter()).toBeNull();
    expect(svc.visibleFindings().length).toBe(4);
  });

  it('a new scan clears any active filter', async () => {
    invoke.and.resolveTo(scanResult());
    svc.path.set('~/app');
    await svc.scan();
    svc.toggleFilter('certificate');
    expect(svc.filter()).toBe('certificate');

    await svc.scan();
    expect(svc.filter()).toBeNull();
  });
});
