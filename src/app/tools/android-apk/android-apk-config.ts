// The Android APK tool's options, kept in the webview's localStorage.
import { InjectionToken } from '@angular/core';
import { browserStorage } from '../../core/browser-storage';
import { AndroidConfig, DEFAULT_ANDROID_CONFIG } from './android-apk.models';

export const ANDROID_CONFIG_KEY = 'wdt.android';

export const ANDROID_STORAGE = new InjectionToken<Storage | null>('ANDROID_STORAGE', {
  providedIn: 'root',
  factory: browserStorage,
});

export function loadAndroidConfig(storage: Storage | null): AndroidConfig {
  const out = { ...DEFAULT_ANDROID_CONFIG };
  try {
    const raw = storage?.getItem(ANDROID_CONFIG_KEY);
    if (!raw) return out;
    const r = JSON.parse(raw) as Record<string, unknown>;
    if (typeof r['outputDir'] === 'string') out.outputDir = r['outputDir'];
    if (r['decompiler'] === 'apktool' || r['decompiler'] === 'jadx') out.decompiler = r['decompiler'];
    if (typeof r['apktoolJar'] === 'string') out.apktoolJar = r['apktoolJar'];
    if (typeof r['showSystem'] === 'boolean') out.showSystem = r['showSystem'];
    if (typeof r['addNetworkConfig'] === 'boolean') out.addNetworkConfig = r['addNetworkConfig'];
    if (typeof r['reinstall'] === 'boolean') out.reinstall = r['reinstall'];
    return out;
  } catch {
    return { ...DEFAULT_ANDROID_CONFIG };
  }
}

export function saveAndroidConfig(storage: Storage | null, config: AndroidConfig): void {
  try {
    storage?.setItem(ANDROID_CONFIG_KEY, JSON.stringify(config));
  } catch {
    // Storage full or blocked: not remembered.
  }
}
