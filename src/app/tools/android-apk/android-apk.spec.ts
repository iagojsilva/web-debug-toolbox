import { deviceLabel, filterPackages, joinPath, pickDevice, stateHint } from './android-apk';
import { AdbDevice, AndroidPackage } from './android-apk.models';

export function pkg(name: string, system = false): AndroidPackage {
  return { name, path: `/data/app/${name}/base.apk`, system };
}

export function device(serial: string, state = 'device', model: string | null = null): AdbDevice {
  return { serial, state, model, product: null, device: null, transportId: null, wireless: serial.includes(':') };
}

describe('android-apk helpers', () => {
  const pkgs = [pkg('com.example.bank'), pkg('com.android.settings', true), pkg('br.com.Shop')];

  it('filters by every word, case-insensitively, hiding system apps unless asked', () => {
    expect(filterPackages(pkgs, '', false).map((p) => p.name)).toEqual(['com.example.bank', 'br.com.Shop']);
    expect(filterPackages(pkgs, '', true).length).toBe(3);
    expect(filterPackages(pkgs, 'shop', false).map((p) => p.name)).toEqual(['br.com.Shop']);
    expect(filterPackages(pkgs, 'com  bank', false).map((p) => p.name)).toEqual(['com.example.bank']);
    expect(filterPackages(pkgs, 'settings', false)).toEqual([]);
    expect(filterPackages(pkgs, 'settings', true).length).toBe(1);
  });

  it('labels devices by model when known', () => {
    expect(deviceLabel(device('R58', 'device', 'Pixel 7'))).toBe('Pixel 7 (R58)');
    expect(deviceLabel(device('R58'))).toBe('R58');
  });

  it('explains unusable states', () => {
    expect(stateHint('device')).toBeNull();
    expect(stateHint('unauthorized')).toContain('Allow USB debugging');
    expect(stateHint('offline')).toContain('Offline');
    expect(stateHint('no permissions')).toContain('udev');
    expect(stateHint('recovery')).toContain('recovery');
  });

  it('keeps the selected device, else picks the first usable one', () => {
    const list = [device('A', 'unauthorized'), device('B'), device('C')];
    expect(pickDevice(list, 'C')).toBe('C');
    expect(pickDevice(list, 'gone')).toBe('B');
    expect(pickDevice(list, null)).toBe('B');
    expect(pickDevice([device('A', 'offline')], null)).toBe('A');
    expect(pickDevice([], 'A')).toBeNull();
  });

  it('joins paths', () => {
    expect(joinPath('/out', 'x')).toBe('/out/x');
    expect(joinPath('/out/', 'x')).toBe('/out/x');
  });
});
