// Pure helpers for the Android APK tool.
import { AdbDevice, AndroidPackage } from './android-apk.models';

/** Apps matching every space-separated word of `query` (case-insensitive), system apps only when asked. */
export function filterPackages(packages: AndroidPackage[], query: string, showSystem: boolean): AndroidPackage[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  return packages.filter(
    (p) => (showSystem || !p.system) && words.every((w) => p.name.toLowerCase().includes(w)),
  );
}

export function deviceUsable(d: AdbDevice): boolean {
  return d.state === 'device';
}

export function deviceLabel(d: AdbDevice): string {
  return d.model ? `${d.model} (${d.serial})` : d.serial;
}

/** What to do about a device that cannot be used yet. */
export function stateHint(state: string): string | null {
  switch (state) {
    case 'device':
      return null;
    case 'unauthorized':
      return 'Unlock the phone and accept "Allow USB debugging?", then refresh.';
    case 'offline':
      return 'Offline: reconnect the cable or turn USB debugging off and on.';
    case 'no permissions':
      return 'No permission to use the USB device (Linux: add a udev rule for it, or run `adb kill-server` and plug it again).';
    case 'authorizing':
      return 'Waiting for the phone to authorize this computer…';
    default:
      return `State "${state}": it cannot be used until it shows as "device".`;
  }
}

/** The device to select after a refresh: the current one if still usable, else the first usable one. */
export function pickDevice(devices: AdbDevice[], current: string | null): string | null {
  if (current && devices.some((d) => d.serial === current)) return current;
  return devices.find(deviceUsable)?.serial ?? devices[0]?.serial ?? null;
}

/** The app's folder name inside the output folder (what the backend creates), for display before a pull. */
export function joinPath(dir: string, name: string): string {
  return dir.endsWith('/') ? dir + name : `${dir}/${name}`;
}
