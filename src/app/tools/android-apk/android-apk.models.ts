// Types for the Android APK tool. Mirror `src-tauri/src/tools/android_apk/models.rs`.

export interface ToolPaths {
  adb: string | null;
  apktool: string | null;
  jadx: string | null;
  java: string | null;
  uberApkSigner: string | null;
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

/** An app already decompiled with apktool in the output folder, offered for rebuilding. */
export interface DecompiledApp {
  package: string;
  appDir: string;
  apktoolDir: string;
  /** Pulled split APKs (base excluded). Non-zero means install uses install-multiple. */
  splitCount: number;
  /** The base APK is still under `apk/`, so the app can be reinstalled after a rebuild. */
  hasApks: boolean;
  networkConfigAdded: boolean;
  /** A previously rebuilt, signed base APK is present under `rebuilt/`. */
  rebuilt: boolean;
}

export interface RebuildRequest {
  appDir: string;
  addNetworkConfig: boolean;
  apktoolJar: string | null;
}

export interface RebuildResult {
  apkPath: string;
  splitApks: string[];
  sizeBytes: number;
  networkConfigAdded: boolean;
  command: string;
  log: string;
  durationMs: number;
}

export interface InstallRequest {
  serial: string;
  apkPath: string;
  splitApks: string[];
  package: string;
  reinstall: boolean;
}

/** What the tool remembers between runs (localStorage). */
export interface AndroidConfig {
  /** Empty = the backend's default (`~/web-debug-toolbox/android`). */
  outputDir: string;
  decompiler: Decompiler;
  /** Used with `java -jar` when there is no `apktool` command. */
  apktoolJar: string;
  showSystem: boolean;
  /** Inject a network security config (trust user CAs) when rebuilding, for proxy interception. */
  addNetworkConfig: boolean;
  /** Uninstall the app before installing a rebuild (needed because the debug signature differs). */
  reinstall: boolean;
}

export const DEFAULT_ANDROID_CONFIG: AndroidConfig = {
  outputDir: '',
  decompiler: 'apktool',
  apktoolJar: '',
  showSystem: false,
  addNetworkConfig: true,
  reinstall: false,
};

/** The long-running step in progress, shown on its button. */
export type AndroidTask = 'pull' | 'decompile' | 'rebuild' | 'install' | 'open' | 'pair' | 'connect';
