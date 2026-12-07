import { Component, OnInit, computed, inject } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { ButtonModule } from 'primeng/button';
import { CheckboxModule } from 'primeng/checkbox';
import { IconFieldModule } from 'primeng/iconfield';
import { InputIconModule } from 'primeng/inputicon';
import { InputTextModule } from 'primeng/inputtext';
import { MessageModule } from 'primeng/message';
import { PanelModule } from 'primeng/panel';
import { ProgressSpinnerModule } from 'primeng/progressspinner';
import { SelectButtonModule } from 'primeng/selectbutton';
import { TagModule } from 'primeng/tag';
import { ToggleSwitchModule } from 'primeng/toggleswitch';
import { TooltipModule } from 'primeng/tooltip';
import { TOOLS } from '../../core/tool-registry';
import { formatSize } from '../request-repeater/format';
import { deviceLabel, deviceUsable, joinPath, stateHint } from './android-apk';
import { AdbDevice, AndroidPackage, Decompiler, DecompiledApp, ToolPaths } from './android-apk.models';
import { AndroidApkService } from './android-apk.service';

interface ToolStatus {
  key: keyof Omit<ToolPaths, 'defaultOutputDir'>;
  label: string;
  missingHint: string;
}

const TOOL_STATUS: ToolStatus[] = [
  { key: 'adb', label: 'adb', missingHint: 'Run `pnpm third-party` in the repository (downloads adb, jadx, apktool and Java into third_party/)' },
  { key: 'jadx', label: 'jadx', missingHint: 'Run `pnpm third-party` in the repository' },
  { key: 'apktool', label: 'apktool', missingHint: 'Run `pnpm third-party` in the repository, or set apktool.jar below' },
  { key: 'uberApkSigner', label: 'signer', missingHint: 'uber-apk-signer, to sign a rebuilt APK. Run `pnpm third-party` in the repository' },
  { key: 'vscode', label: 'VS Code', missingHint: "In VS Code: Command Palette → Shell Command: Install 'code' command in PATH" },
];

@Component({
  selector: 'app-android-apk',
  imports: [
    FormsModule,
    ButtonModule,
    CheckboxModule,
    IconFieldModule,
    InputIconModule,
    InputTextModule,
    MessageModule,
    PanelModule,
    ProgressSpinnerModule,
    SelectButtonModule,
    TagModule,
    ToggleSwitchModule,
    TooltipModule,
  ],
  templateUrl: './android-apk.component.html',
  styleUrl: './android-apk.component.scss',
})
export class AndroidApkComponent implements OnInit {
  readonly svc = inject(AndroidApkService);

  private readonly tool = TOOLS.find((t) => t.id === 'android-apk');
  readonly toolName = this.tool?.name ?? 'Android APKs';
  readonly toolDescription = this.tool?.description ?? '';

  readonly toolStatus = TOOL_STATUS;
  readonly decompilerOptions: { label: string; value: Decompiler; hint: string }[] = [
    { label: 'apktool (smali)', value: 'apktool', hint: 'Smali + decoded resources and AndroidManifest.xml; can be rebuilt' },
    { label: 'jadx (Java)', value: 'jadx', hint: 'Java sources: the easiest to read, but cannot be rebuilt' },
  ];
  readonly formatSize = formatSize;
  readonly deviceLabel = deviceLabel;
  readonly deviceUsable = deviceUsable;
  readonly stateHint = stateHint;

  /** Whether the chosen decompiler can run. */
  readonly decompilerMissing = computed(() => {
    const t = this.svc.tools();
    if (!t) return null;
    const c = this.svc.config();
    if (c.decompiler === 'jadx') return t.jadx ? null : 'jadx was not found';
    if (t.apktool) return null;
    return c.apktoolJar.trim() ? null : 'apktool was not found: install it or set the path to apktool.jar';
  });

  /** Why a rebuild can't run yet (needs an apktool decompile, apktool and the signer). */
  readonly rebuildMissing = computed(() => {
    const t = this.svc.tools();
    if (!t) return null;
    if (!this.svc.canRebuild()) return 'Decompile with apktool first (jadx output cannot be rebuilt).';
    const c = this.svc.config();
    if (!t.apktool && !c.apktoolJar.trim()) return 'apktool was not found: install it or set the path to apktool.jar.';
    if (!t.uberApkSigner) return 'uber-apk-signer was not found. Run `pnpm third-party` in the repository.';
    return null;
  });

  /** Why a disk-listed app can't be rebuilt (missing apktool/signer); null when it can. */
  readonly diskRebuildMissing = computed(() => {
    const t = this.svc.tools();
    if (!t) return null;
    const c = this.svc.config();
    if (!t.apktool && !c.apktoolJar.trim()) return 'apktool was not found: install it or set the path to apktool.jar.';
    if (!t.uberApkSigner) return 'uber-apk-signer was not found. Run `pnpm third-party` in the repository.';
    return null;
  });

  /** Where the selected app will be pulled to. */
  readonly targetDir = computed(() => {
    const pkg = this.svc.selectedPackage();
    const dir = this.svc.outputDir();
    return pkg && dir ? joinPath(dir, pkg) : '';
  });

  ngOnInit(): void {
    void this.svc.init();
  }

  trackPackage(_: number, p: AndroidPackage): string {
    return p.name;
  }

  trackDevice(_: number, d: AdbDevice): string {
    return d.serial;
  }

  trackApp(_: number, a: DecompiledApp): string {
    return a.appDir;
  }

  totalSize(): number {
    return this.svc.currentPull()?.files.reduce((n, f) => n + f.sizeBytes, 0) ?? 0;
  }

  async copy(text: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      // Clipboard blocked: nothing to do.
    }
  }
}
