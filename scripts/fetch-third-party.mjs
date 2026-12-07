#!/usr/bin/env node
// Downloads the programs the Android APKs tool runs into third_party/, so nothing has to be
// installed system-wide (no Homebrew, no sudo):
//   third_party/platform-tools/  adb (Android SDK platform-tools, from Google)
//   third_party/jre/             a Java runtime (Eclipse Temurin, from Adoptium) for jadx/apktool
//   third_party/jadx/            jadx (from its GitHub release)
//   third_party/apktool/         apktool.jar (from its GitHub release)
//   third_party/uber-apk-signer/ uber-apk-signer.jar (zipalign + sign the rebuilt APK)
//   third_party/bin/             small wrappers (adb, java, jadx, apktool, uber-apk-signer) — the app looks here first
//
// Usage: pnpm third-party [--force] [--only adb,jre,jadx,apktool]
// Needs `unzip` and `tar` (present on macOS and most Linux distributions). Plain Node, no dependencies.
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const DIR = path.join(ROOT, 'third_party');
const BIN = path.join(DIR, 'bin');

export const VERSIONS = {
  jadx: '1.5.7',
  apktool: '2.12.1',
  // Self-contained APK signer: embedded debug keystore + zipalign, runs on the JRE (no JDK/keytool).
  uberApkSigner: '1.3.0',
  java: '21',
};

/** Download sources for a platform (`darwin`/`linux`) and CPU (`arm64`/`x64`). */
export function sources(platform, arch) {
  const google = { darwin: 'darwin', linux: 'linux' }[platform];
  const adoptOs = { darwin: 'mac', linux: 'linux' }[platform];
  const adoptArch = { arm64: 'aarch64', x64: 'x64' }[arch];
  if (!google || !adoptOs || !adoptArch) {
    throw new Error(`unsupported platform ${platform}/${arch} (macOS and Linux on arm64/x64 only)`);
  }
  return {
    adb: `https://dl.google.com/android/repository/platform-tools-latest-${google}.zip`,
    jre: `https://api.adoptium.net/v3/binary/latest/${VERSIONS.java}/ga/${adoptOs}/${adoptArch}/jre/hotspot/normal/eclipse`,
    jadx: `https://github.com/skylot/jadx/releases/download/v${VERSIONS.jadx}/jadx-${VERSIONS.jadx}.zip`,
    apktool: `https://github.com/iBotPeaches/Apktool/releases/download/v${VERSIONS.apktool}/apktool_${VERSIONS.apktool}.jar`,
    uberApkSigner: `https://github.com/patrickfav/uber-apk-signer/releases/download/v${VERSIONS.uberApkSigner}/uber-apk-signer-${VERSIONS.uberApkSigner}.jar`,
  };
}

/** The wrapper scripts written to third_party/bin, given the JRE home relative to third_party/. */
export function wrappers(jreHomeRel) {
  const head = '#!/bin/sh\n# Written by scripts/fetch-third-party.mjs\nD="$(cd "$(dirname "$0")/.." && pwd)"\n';
  return {
    adb: `${head}exec "$D/platform-tools/adb" "$@"\n`,
    java: `${head}exec "$D/${jreHomeRel}/bin/java" "$@"\n`,
    jadx: `${head}JAVA_HOME="$D/${jreHomeRel}" exec "$D/jadx/bin/jadx" "$@"\n`,
    apktool: `${head}exec "$D/${jreHomeRel}/bin/java" -jar "$D/apktool/apktool.jar" "$@"\n`,
    'uber-apk-signer': `${head}exec "$D/${jreHomeRel}/bin/java" -jar "$D/uber-apk-signer/uber-apk-signer.jar" "$@"\n`,
  };
}

/** The JRE home (the folder holding bin/java) inside an extracted JRE folder, relative to `base`. */
export function findJavaHome(base, rel = '') {
  const dir = path.join(base, rel);
  if (fs.existsSync(path.join(dir, 'bin', 'java'))) return rel;
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    if (!e.isDirectory() || e.name.startsWith('.') || e.name === 'legal') continue;
    const found = findJavaHome(base, path.join(rel, e.name));
    if (found !== null) return found;
  }
  return null;
}

async function download(url, dest) {
  process.stdout.write(`  ↓ ${url}\n`);
  const res = await fetch(url, { redirect: 'follow' });
  if (!res.ok) throw new Error(`GET ${url}: HTTP ${res.status}`);
  const buf = Buffer.from(await res.arrayBuffer());
  fs.writeFileSync(dest, buf);
  process.stdout.write(`    ${(buf.length / 1024 / 1024).toFixed(1)} MB\n`);
}

function fresh(dir) {
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(dir, { recursive: true });
}

function run(cmd, args) {
  execFileSync(cmd, args, { stdio: ['ignore', 'ignore', 'inherit'] });
}

async function main() {
  const argv = process.argv.slice(2);
  const force = argv.includes('--force');
  const onlyIdx = argv.indexOf('--only');
  const only = onlyIdx >= 0 ? new Set((argv[onlyIdx + 1] ?? '').split(',')) : null;
  const want = (k) => !only || only.has(k);
  const src = sources(process.platform, os.arch());
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'wdt-third-party-'));
  fs.mkdirSync(BIN, { recursive: true });

  try {
    if (want('adb') && (force || !fs.existsSync(path.join(DIR, 'platform-tools', 'adb')))) {
      console.log('adb (Android platform-tools)');
      const zip = path.join(tmp, 'pt.zip');
      await download(src.adb, zip);
      fs.rmSync(path.join(DIR, 'platform-tools'), { recursive: true, force: true });
      run('unzip', ['-q', '-o', zip, '-d', DIR]); // the zip holds platform-tools/
    }

    const jreDir = path.join(DIR, 'jre');
    if (want('jre') && (force || !fs.existsSync(jreDir) || findJavaHome(jreDir) === null)) {
      console.log(`Java ${VERSIONS.java} runtime (Eclipse Temurin)`);
      const tgz = path.join(tmp, 'jre.tar.gz');
      await download(src.jre, tgz);
      fresh(jreDir);
      run('tar', ['-xzf', tgz, '-C', jreDir]);
    }

    if (want('jadx') && (force || !fs.existsSync(path.join(DIR, 'jadx', 'bin', 'jadx')))) {
      console.log(`jadx ${VERSIONS.jadx}`);
      const zip = path.join(tmp, 'jadx.zip');
      await download(src.jadx, zip);
      fresh(path.join(DIR, 'jadx'));
      run('unzip', ['-q', '-o', zip, '-d', path.join(DIR, 'jadx')]);
      fs.chmodSync(path.join(DIR, 'jadx', 'bin', 'jadx'), 0o755);
    }

    if (want('apktool') && (force || !fs.existsSync(path.join(DIR, 'apktool', 'apktool.jar')))) {
      console.log(`apktool ${VERSIONS.apktool}`);
      fresh(path.join(DIR, 'apktool'));
      await download(src.apktool, path.join(DIR, 'apktool', 'apktool.jar'));
    }

    if (want('uberApkSigner') && (force || !fs.existsSync(path.join(DIR, 'uber-apk-signer', 'uber-apk-signer.jar')))) {
      console.log(`uber-apk-signer ${VERSIONS.uberApkSigner}`);
      fresh(path.join(DIR, 'uber-apk-signer'));
      await download(src.uberApkSigner, path.join(DIR, 'uber-apk-signer', 'uber-apk-signer.jar'));
    }
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }

  // Wrappers for whatever is present.
  const jreRel = fs.existsSync(path.join(DIR, 'jre')) ? findJavaHome(DIR, 'jre') : null;
  const w = wrappers(jreRel ?? 'jre');
  const present = {
    adb: fs.existsSync(path.join(DIR, 'platform-tools', 'adb')),
    java: jreRel !== null,
    jadx: jreRel !== null && fs.existsSync(path.join(DIR, 'jadx', 'bin', 'jadx')),
    apktool: jreRel !== null && fs.existsSync(path.join(DIR, 'apktool', 'apktool.jar')),
    'uber-apk-signer': jreRel !== null && fs.existsSync(path.join(DIR, 'uber-apk-signer', 'uber-apk-signer.jar')),
  };
  console.log('\nthird_party/bin:');
  for (const [name, ok] of Object.entries(present)) {
    const p = path.join(BIN, name);
    if (ok) {
      fs.writeFileSync(p, w[name], { mode: 0o755 });
      fs.chmodSync(p, 0o755);
    } else {
      fs.rmSync(p, { force: true });
    }
    console.log(`  ${ok ? '✓' : '✗'} ${name}`);
  }
  console.log('\nDone. In the app, press Refresh in Android APKs (no restart needed).');
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main().catch((e) => {
    console.error(`third-party: ${e.message}`);
    process.exit(1);
  });
}
