import { TestBed } from '@angular/core/testing';
import { TauriService } from '../../core/tauri.service';
import { ScanResult } from './secret-scanner.models';
import { SecretScannerService } from './secret-scanner.service';

function scanResult(overrides: Partial<ScanResult> = {}): ScanResult {
  return {
    root: '/home/me/app',
    filesScanned: 10,
    filesSkipped: 2,
    findings: [
      { rule: 'AWS Access Key ID', file: '.env', line: 1, column: 20, preview: 'AKIA…9PQR', length: 20, confidence: 'high' },
      {
        rule: 'High-entropy string near "token"',
        file: 'src/a.ts',
        line: 3,
        column: 15,
        preview: 'aZ3k…S0tY',
        length: 32,
        confidence: 'medium',
      },
    ],
    truncated: false,
    ...overrides,
  };
}

describe('SecretScannerService', () => {
  let svc: SecretScannerService;
  let invoke: jasmine.Spy;

  beforeEach(() => {
    invoke = jasmine.createSpy('invoke');
    TestBed.configureTestingModule({
      providers: [{ provide: TauriService, useValue: { invoke } }],
    });
    svc = TestBed.inject(SecretScannerService);
  });

  it('scans the given folder and exposes the result and counts', async () => {
    invoke.and.resolveTo(scanResult());
    svc.path.set('  ~/app  ');

    await svc.scan();

    expect(invoke).toHaveBeenCalledWith('secret_scanner_scan', { path: '~/app' });
    expect(svc.result()?.filesScanned).toBe(10);
    expect(svc.findings().length).toBe(2);
    expect(svc.highCount()).toBe(1);
    expect(svc.mediumCount()).toBe(1);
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
});
