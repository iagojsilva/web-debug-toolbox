import { Injectable, computed, effect, inject, signal } from '@angular/core';
import { TauriService, toAppError } from '../../core/tauri.service';
import { ANDROID_STORAGE, loadAndroidConfig, saveAndroidConfig } from './android-apk-config';
import { deviceUsable, filterPackages, pickDevice } from './android-apk';
import {
  AdbDevice,
  AndroidConfig,
  AndroidPackage,
  AndroidTask,
  DecompileRequest,
  DecompileResult,
  PullResult,
  ToolPaths,
} from './android-apk.models';

/** State of the Android APK tool. Root-provided: kept while navigating. */
@Injectable({ providedIn: 'root' })
export class AndroidApkService {
  private readonly tauri = inject(TauriService);
  private readonly storage = inject(ANDROID_STORAGE);

  readonly config = signal<AndroidConfig>(loadAndroidConfig(this.storage));
  readonly tools = signal<ToolPaths | null>(null);

  readonly devices = signal<AdbDevice[]>([]);
  readonly loadingDevices = signal(false);
  readonly selectedSerial = signal<string | null>(null);

  readonly packages = signal<AndroidPackage[]>([]);
  /** The device `packages` belong to. */
  readonly packagesSerial = signal<string | null>(null);
  readonly loadingPackages = signal(false);
  readonly query = signal('');
  readonly selectedPackage = signal<string | null>(null);

  /** Last pull and decompile per package (`serial|package`). */
  readonly pulls = signal<Record<string, PullResult>>({});
  readonly decompiles = signal<Record<string, DecompileResult>>({});

  readonly task = signal<AndroidTask | null>(null);
  readonly error = signal<string | null>(null);
  readonly info = signal<string | null>(null);

  // Wireless debugging inputs.
  readonly pairAddress = signal('');
  readonly pairCode = signal('');
  readonly connectAddress = signal('');

  readonly selectedDevice = computed(() => this.devices().find((d) => d.serial === this.selectedSerial()) ?? null);
  readonly deviceReady = computed(() => {
    const d = this.selectedDevice();
    return !!d && deviceUsable(d);
  });
  readonly visiblePackages = computed(() =>
    filterPackages(this.packages(), this.query(), this.config().showSystem),
  );
  readonly systemCount = computed(() => this.packages().filter((p) => p.system).length);
  readonly outputDir = computed(() => this.config().outputDir.trim() || this.tools()?.defaultOutputDir || '');
  readonly currentKey = computed(() => {
    const s = this.selectedSerial();
    const p = this.selectedPackage();
    return s && p ? `${s}|${p}` : null;
  });
  readonly currentPull = computed(() => {
    const k = this.currentKey();
    return k ? (this.pulls()[k] ?? null) : null;
  });
  readonly currentDecompile = computed(() => {
    const k = this.currentKey();
    return k ? (this.decompiles()[k] ?? null) : null;
  });
  readonly busy = computed(() => this.task() !== null);

  private started = false;

  constructor() {
    effect(() => saveAndroidConfig(this.storage, this.config()));
  }

  /** First visit: find the programs and list the devices. */
  async init(): Promise<void> {
    if (this.started) return;
    this.started = true;
    await this.loadTools();
    await this.refreshDevices();
  }

  setConfig<K extends keyof AndroidConfig>(key: K, value: AndroidConfig[K]): void {
    this.config.update((c) => ({ ...c, [key]: value }));
  }

  /** The Refresh button: looks for the programs again (one may have just been installed) and lists the devices. */
  async refresh(): Promise<void> {
    await this.loadTools();
    await this.refreshDevices();
  }

  async loadTools(): Promise<void> {
    try {
      this.tools.set(await this.tauri.invoke<ToolPaths>('android_tools'));
    } catch (e) {
      this.error.set(toAppError(e).message);
    }
  }

  async refreshDevices(): Promise<void> {
    if (this.loadingDevices()) return;
    this.loadingDevices.set(true);
    try {
      const devices = await this.tauri.invoke<AdbDevice[]>('android_devices');
      this.devices.set(devices);
      const pick = pickDevice(devices, this.selectedSerial());
      if (pick !== this.selectedSerial() || (pick && this.packagesSerial() !== pick)) {
        await this.selectDevice(pick);
      }
    } catch (e) {
      this.devices.set([]);
      this.error.set(toAppError(e).message);
    } finally {
      this.loadingDevices.set(false);
    }
  }

  async selectDevice(serial: string | null): Promise<void> {
    if (serial !== this.selectedSerial()) {
      this.selectedSerial.set(serial);
      this.selectedPackage.set(null);
    }
    if (serial === null) {
      this.packages.set([]);
      this.packagesSerial.set(null);
      return;
    }
    if (this.deviceReady()) await this.loadPackages();
    else {
      this.packages.set([]);
      this.packagesSerial.set(null);
    }
  }

  async loadPackages(): Promise<void> {
    const serial = this.selectedSerial();
    if (!serial || this.loadingPackages()) return;
    this.loadingPackages.set(true);
    try {
      const pkgs = await this.tauri.invoke<AndroidPackage[]>('android_packages', { serial });
      if (this.selectedSerial() !== serial) return; // switched device meanwhile
      this.packages.set(pkgs);
      this.packagesSerial.set(serial);
      if (this.selectedPackage() && !pkgs.some((p) => p.name === this.selectedPackage())) {
        this.selectedPackage.set(null);
      }
    } catch (e) {
      this.error.set(toAppError(e).message);
    } finally {
      this.loadingPackages.set(false);
    }
  }

  selectPackage(name: string | null): void {
    this.selectedPackage.set(name);
  }

  /** Runs one step; returns its result, or null after showing its error. */
  private async run<T>(task: AndroidTask, fn: () => Promise<T>): Promise<T | null> {
    if (this.busy()) return null;
    this.task.set(task);
    this.error.set(null);
    this.info.set(null);
    try {
      return await fn();
    } catch (e) {
      this.error.set(toAppError(e).message);
      return null;
    } finally {
      this.task.set(null);
    }
  }

  async pair(): Promise<boolean> {
    const msg = await this.run('pair', () =>
      this.tauri.invoke<string>('android_pair', { address: this.pairAddress(), code: this.pairCode() }),
    );
    if (msg === null) return false;
    this.info.set(`${msg}. Now connect with the IP:port shown on the Wireless debugging screen.`);
    this.pairCode.set('');
    // The connect address has the same IP and usually another port.
    if (!this.connectAddress()) this.connectAddress.set(this.pairAddress().split(':').slice(0, -1).join(':') + ':');
    return true;
  }

  async connect(): Promise<boolean> {
    const address = this.connectAddress().trim();
    const msg = await this.run('connect', () => this.tauri.invoke<string>('android_connect', { address }));
    if (msg === null) return false;
    this.info.set(msg);
    this.selectedSerial.set(address);
    await this.refreshDevices();
    return true;
  }

  async disconnect(serial: string): Promise<void> {
    try {
      await this.tauri.invoke<string>('android_disconnect', { serial });
    } catch (e) {
      this.error.set(toAppError(e).message);
    }
    await this.refreshDevices();
  }

  async pull(): Promise<PullResult | null> {
    const serial = this.selectedSerial();
    const pkg = this.selectedPackage();
    const key = this.currentKey();
    if (!serial || !pkg || !key) return null;
    const res = await this.run('pull', () =>
      this.tauri.invoke<PullResult>('android_pull', { serial, package: pkg, outputDir: this.outputDir() }),
    );
    if (res) {
      this.pulls.update((p) => ({ ...p, [key]: res }));
      this.decompiles.update((d) => {
        const next = { ...d };
        delete next[key];
        return next;
      });
    }
    return res;
  }

  async decompile(): Promise<DecompileResult | null> {
    const pulled = this.currentPull();
    const key = this.currentKey();
    if (!pulled || !key) return null;
    const c = this.config();
    const request: DecompileRequest = {
      appDir: pulled.appDir,
      decompiler: c.decompiler,
      apktoolJar: c.apktoolJar.trim() || null,
    };
    const res = await this.run('decompile', () => this.tauri.invoke<DecompileResult>('android_decompile', { request }));
    if (res) this.decompiles.update((d) => ({ ...d, [key]: res }));
    return res;
  }

  async openInVsCode(path?: string): Promise<boolean> {
    const target = path ?? this.currentDecompile()?.outputDir ?? this.currentPull()?.appDir;
    if (!target) return false;
    const ok = await this.run('open', () => this.tauri.invoke<string>('android_open_vscode', { path: target }));
    return ok !== null;
  }

  async reveal(path: string): Promise<void> {
    try {
      await this.tauri.invoke<void>('android_reveal', { path });
    } catch (e) {
      this.error.set(toAppError(e).message);
    }
  }

  /** Pull → decompile → open in VS Code, stopping at the first failure. */
  async pullDecompileOpen(): Promise<boolean> {
    if (!(await this.pull())) return false;
    if (!(await this.decompile())) return false;
    return this.openInVsCode();
  }
}
