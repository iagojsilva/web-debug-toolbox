// Types for the Android APK tool. Mirror `src-tauri/src/tools/android_apk/models.rs`.

export interface ToolPaths {
  adb: string | null;
  apktool: string | null;
  jadx: string | null;
  java: string | null;
  vscode: string | null;
  defaultOutputDir: string | null;
}

export interface AdbDevice {
  serial: string;
  /** `device` when usable; also `unauthorized`, `offline`, `no permissions`… */
  state: string;
  model: string | null;
  product: string | null;
  device: string | null;
  transportId: string | null;
  wireless: boolean;
}

export interface AndroidPackage {
  name: string;
  /** Base APK path on the device. */
  path: string;
  system: boolean;
}

export interface PulledFile {
  name: string;
  remotePath: string;
  localPath: string;
  sizeBytes: number;
}

export interface PullResult {
  package: string;
  appDir: string;
  apkDir: string;
  versionName: string | null;
  files: PulledFile[];
}

export type Decompiler = 'apktool' | 'jadx';

export interface DecompileRequest {
  appDir: string;
  decompiler: Decompiler;
  apktoolJar: string | null;
}

export interface DecompileResult {
  outputDir: string;
  command: string;
  log: string;
  withErrors: boolean;
  durationMs: number;
}

/** What the tool remembers between runs (localStorage). */
export interface AndroidConfig {
  /** Empty = the backend's default (`~/web-debug-toolbox/android`). */
  outputDir: string;
  decompiler: Decompiler;
  /** Used with `java -jar` when there is no `apktool` command. */
  apktoolJar: string;
  showSystem: boolean;
}

export const DEFAULT_ANDROID_CONFIG: AndroidConfig = {
  outputDir: '',
  decompiler: 'jadx',
  apktoolJar: '',
  showSystem: false,
};

/** The long-running step in progress, shown on its button. */
export type AndroidTask = 'pull' | 'decompile' | 'open' | 'pair' | 'connect';
