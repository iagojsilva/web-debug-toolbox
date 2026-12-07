import { TestBed } from '@angular/core/testing';
import { TauriService } from '../../core/tauri.service';
import { memoryStorage } from '../request-repeater/repeater-persistence.spec';
import { ANDROID_CONFIG_KEY, ANDROID_STORAGE } from './android-apk-config';
import { device, pkg } from './android-apk.spec';
import { DecompileResult, DecompiledApp, PullResult, RebuildResult, ToolPaths } from './android-apk.models';
import { AndroidApkService } from './android-apk.service';

const TOOLS: ToolPaths = {
  adb: '/usr/bin/adb',
  apktool: '/usr/bin/apktool',
  jadx: '/usr/bin/jadx',
  java: '/usr/bin/java',
  uberApkSigner: '/usr/bin/uber-apk-signer',
  vscode: '/usr/bin/code',
  defaultOutputDir: '/home/me/web-debug-toolbox/android',
};

const PULL: PullResult = {
  package: 'com.example.app',
  appDir: '/home/me/web-debug-toolbox/android/com.example.app',
  apkDir: '/home/me/web-debug-toolbox/android/com.example.app/apk',
  versionName: '1.0',
  files: [{ name: 'base.apk', remotePath: '/data/app/x/base.apk', localPath: '/x/base.apk', sizeBytes: 10 }],
};

const DECOMPILED: DecompileResult = {
  outputDir: PULL.appDir + '/jadx',
  command: 'jadx -d …',
  log: '',
  withErrors: false,
  durationMs: 1200,
};

const DECOMPILED_APKTOOL: DecompileResult = {
  outputDir: PULL.appDir + '/apktool',
  command: 'apktool d …',
  log: '',
  withErrors: false,
  durationMs: 2000,
};

const REBUILT: RebuildResult = {
  apkPath: PULL.appDir + '/rebuilt/base-aligned-debugSigned.apk',
  splitApks: [PULL.appDir + '/rebuilt/split_config.arm64_v8a-aligned-debugSigned.apk'],
  sizeBytes: 5000,
  networkConfigAdded: true,
  command: 'apktool b …\nuber-apk-signer …',
  log: '',
  durationMs: 3000,
};

const DECOMPILED_APPS: DecompiledApp[] = [
  {
    package: 'com.example.app',
    appDir: PULL.appDir,
    apktoolDir: PULL.appDir + '/apktool',
    splitCount: 1,
    hasApks: true,
    networkConfigAdded: false,
    rebuilt: false,
  },
  {
    package: 'com.other.app',
    appDir: '/home/me/web-debug-toolbox/android/com.other.app',
    apktoolDir: '/home/me/web-debug-toolbox/android/com.other.app/apktool',
    splitCount: 0,
    hasApks: true,
    networkConfigAdded: true,
    rebuilt: true,
  },
];

describe('AndroidApkService', () => {
  let svc: AndroidApkService;
  let storage: Storage;
  let invoke: jasmine.Spy;
  let responses: Record<string, (args: Record<string, unknown>) => unknown>;

  beforeEach(() => {
    storage = memoryStorage();
    responses = {
      android_tools: () => TOOLS,
      android_devices: () => [device('UNAUTH', 'unauthorized'), device('R58', 'device', 'Pixel 7')],
      android_packages: () => [pkg('com.example.app'), pkg('com.android.settings', true)],
      android_pull: () => PULL,
      android_decompile: () => DECOMPILED,
      android_rebuild: () => REBUILT,
      android_install: () => 'Installed. Open the app on the device to test it.',
      android_open_vscode: () => 'code',
      android_pair: () => 'Successfully paired to 10.0.0.5:37000',
      android_connect: () => 'connected to 10.0.0.5:41000',
      android_decompiled: () => DECOMPILED_APPS,
    };
    invoke = jasmine.createSpy('invoke').and.callFake((cmd: string, args: Record<string, unknown>) => {
      const r = responses[cmd];
      if (!r) return Promise.reject({ kind: 'internal', message: `unexpected ${cmd}` });
      try {
        return Promise.resolve(r(args ?? {}));
      } catch (e) {
        return Promise.reject(e);
      }
    });
    TestBed.configureTestingModule({
      providers: [
        { provide: TauriService, useValue: { invoke } },
        { provide: ANDROID_STORAGE, useFactory: () => storage },
      ],
    });
    svc = TestBed.inject(AndroidApkService);
  });

  const commands = () => invoke.calls.allArgs().map(([cmd]) => cmd as string);

  it('init finds the tools, picks the first usable device and lists its apps', async () => {
    await svc.init();
    expect(svc.tools()).toEqual(TOOLS);
    expect(svc.selectedSerial()).toBe('R58');
    expect(svc.deviceReady()).toBeTrue();
    expect(invoke).toHaveBeenCalledWith('android_packages', { serial: 'R58' });
    expect(svc.visiblePackages().map((p) => p.name)).toEqual(['com.example.app']);
    expect(svc.systemCount()).toBe(1);
    expect(svc.outputDir()).toBe(TOOLS.defaultOutputDir!);

    await svc.init(); // only once
    expect(commands().filter((c) => c === 'android_tools').length).toBe(1);
  });

  it('refresh looks for the programs again', async () => {
    await svc.init();
    responses['android_tools'] = () => ({ ...TOOLS, apktool: '/opt/homebrew/bin/apktool' });
    await svc.refresh();
    expect(svc.tools()?.apktool).toBe('/opt/homebrew/bin/apktool');
    expect(commands().filter((c) => c === 'android_devices').length).toBe(2);
  });

  it('does not list apps of an unauthorized device', async () => {
    await svc.init();
    await svc.selectDevice('UNAUTH');
    expect(svc.deviceReady()).toBeFalse();
    expect(svc.packages()).toEqual([]);
  });

  it('shows adb errors', async () => {
    responses['android_devices'] = () => {
      throw { kind: 'io', message: 'adb was not found' };
    };
    await svc.init();
    expect(svc.error()).toBe('adb was not found');
    expect(svc.devices()).toEqual([]);
  });

  it('pulls into the output folder, decompiles with the chosen tool and opens VS Code', async () => {
    await svc.init();
    svc.selectPackage('com.example.app');
    svc.setConfig('outputDir', '~/apks');
    svc.setConfig('decompiler', 'jadx');
    expect(await svc.pullDecompileOpen()).toBeTrue();

    expect(invoke).toHaveBeenCalledWith('android_pull', { serial: 'R58', package: 'com.example.app', outputDir: '~/apks' });
    expect(invoke).toHaveBeenCalledWith('android_decompile', {
      request: { appDir: PULL.appDir, decompiler: 'jadx', apktoolJar: null },
    });
    expect(invoke).toHaveBeenCalledWith('android_open_vscode', { path: DECOMPILED.outputDir });
    expect(svc.currentPull()).toEqual(PULL);
    expect(svc.currentDecompile()).toEqual(DECOMPILED);
    expect(svc.busy()).toBeFalse();
    TestBed.tick();
    expect(JSON.parse(storage.getItem(ANDROID_CONFIG_KEY)!).outputDir).toBe('~/apks');
  });

  it('stops the flow at the first failure', async () => {
    responses['android_decompile'] = () => {
      throw { kind: 'io', message: 'jadx failed' };
    };
    await svc.init();
    svc.selectPackage('com.example.app');
    expect(await svc.pullDecompileOpen()).toBeFalse();
    expect(svc.error()).toBe('jadx failed');
    expect(commands()).not.toContain('android_open_vscode');
    expect(svc.currentPull()).toEqual(PULL);
    expect(svc.currentDecompile()).toBeNull();
  });

  it('a new pull forgets the previous decompile', async () => {
    await svc.init();
    svc.selectPackage('com.example.app');
    await svc.pull();
    await svc.decompile();
    expect(svc.currentDecompile()).not.toBeNull();
    await svc.pull();
    expect(svc.currentDecompile()).toBeNull();
  });

  it('sends apktool.jar when set', async () => {
    await svc.init();
    svc.selectPackage('com.example.app');
    svc.setConfig('decompiler', 'apktool');
    svc.setConfig('apktoolJar', ' ~/apktool.jar ');
    await svc.pull();
    await svc.decompile();
    expect(invoke).toHaveBeenCalledWith('android_decompile', {
      request: { appDir: PULL.appDir, decompiler: 'apktool', apktoolJar: '~/apktool.jar' },
    });
  });

  async function decompiledWithApktool(): Promise<void> {
    await svc.init();
    svc.selectPackage('com.example.app');
    svc.setConfig('decompiler', 'apktool');
    await svc.pull();
    responses['android_decompile'] = () => DECOMPILED_APKTOOL;
    await svc.decompile();
  }

  it('can only rebuild after an apktool decompile', async () => {
    await svc.init();
    svc.selectPackage('com.example.app');
    svc.setConfig('decompiler', 'jadx');
    await svc.pull();
    await svc.decompile(); // jadx
    expect(svc.canRebuild()).toBeFalse();
    expect(await svc.rebuild()).toBeNull();

    responses['android_decompile'] = () => DECOMPILED_APKTOOL;
    svc.setConfig('decompiler', 'apktool');
    await svc.decompile();
    expect(svc.canRebuild()).toBeTrue();
  });

  it('rebuilds with the network config and installs, chaining the two', async () => {
    await decompiledWithApktool();
    svc.setConfig('addNetworkConfig', true);
    svc.setConfig('reinstall', true);
    expect(await svc.rebuildAndInstall()).toBeTrue();

    expect(invoke).toHaveBeenCalledWith('android_rebuild', {
      request: { appDir: PULL.appDir, addNetworkConfig: true, apktoolJar: null },
    });
    expect(invoke).toHaveBeenCalledWith('android_install', {
      request: {
        serial: 'R58',
        apkPath: REBUILT.apkPath,
        splitApks: REBUILT.splitApks,
        package: 'com.example.app',
        reinstall: true,
      },
    });
    expect(svc.currentRebuild()).toEqual(REBUILT);
    expect(svc.info()).toContain('Installed');
  });

  it('a new decompile forgets the previous rebuild', async () => {
    await decompiledWithApktool();
    await svc.rebuild();
    expect(svc.currentRebuild()).toEqual(REBUILT);
    await svc.decompile();
    expect(svc.currentRebuild()).toBeNull();
  });

  it('surfaces an install error and does not chain', async () => {
    await decompiledWithApktool();
    responses['android_install'] = () => {
      throw { kind: 'io', message: 'Turn on "Uninstall original first"' };
    };
    expect(await svc.rebuildAndInstall()).toBeFalse();
    expect(svc.error()).toContain('Uninstall original first');
    expect(svc.currentRebuild()).toEqual(REBUILT);
  });

  it('lists the decompiled apps on disk on init, scanning the output folder', async () => {
    svc.setConfig('outputDir', '~/apks');
    await svc.init();
    expect(invoke).toHaveBeenCalledWith('android_decompiled', { outputDir: '~/apks' });
    expect(svc.decompiledApps()).toEqual(DECOMPILED_APPS);
  });

  it('rebuilds a disk-listed app and rescans to refresh its flags', async () => {
    await svc.init();
    const app = svc.decompiledApps()[0];
    svc.setConfig('addNetworkConfig', true);
    const res = await svc.rebuildApp(app);
    expect(res).toEqual(REBUILT);
    expect(invoke).toHaveBeenCalledWith('android_rebuild', {
      request: { appDir: app.appDir, addNetworkConfig: true, apktoolJar: null },
    });
    expect(svc.diskRebuild(app)).toEqual(REBUILT);
    // The rescan runs after a successful rebuild.
    expect(commands().filter((c) => c === 'android_decompiled').length).toBe(2);
    expect(svc.busyAppDir()).toBeNull();
  });

  it('rebuilds then installs a disk-listed app on the selected device', async () => {
    await svc.init();
    const app = svc.decompiledApps()[0];
    expect(await svc.rebuildAndInstallApp(app)).toBeTrue();
    expect(invoke).toHaveBeenCalledWith('android_install', {
      request: {
        serial: 'R58',
        apkPath: REBUILT.apkPath,
        splitApks: REBUILT.splitApks,
        package: 'com.example.app',
        reinstall: false,
      },
    });
    expect(svc.info()).toContain('Installed');
  });

  it('does not install a disk-listed app without a usable device', async () => {
    responses['android_devices'] = () => [device('UNAUTH', 'unauthorized')];
    await svc.init();
    const app = svc.decompiledApps()[0];
    await svc.rebuildApp(app);
    expect(await svc.installApp(app)).toBeFalse();
    expect(commands()).not.toContain('android_install');
  });

  it('pairs, then connects and selects the wireless device', async () => {
    await svc.init();
    svc.pairAddress.set('10.0.0.5:37000');
    svc.pairCode.set('123456');
    expect(await svc.pair()).toBeTrue();
    expect(invoke).toHaveBeenCalledWith('android_pair', { address: '10.0.0.5:37000', code: '123456' });
    expect(svc.pairCode()).toBe('');
    expect(svc.connectAddress()).toBe('10.0.0.5:');

    responses['android_devices'] = () => [device('R58', 'device'), device('10.0.0.5:41000', 'device', 'Pixel 8')];
    svc.connectAddress.set('10.0.0.5:41000');
    expect(await svc.connect()).toBeTrue();
    expect(svc.selectedSerial()).toBe('10.0.0.5:41000');
    expect(invoke).toHaveBeenCalledWith('android_packages', { serial: '10.0.0.5:41000' });
  });
});
