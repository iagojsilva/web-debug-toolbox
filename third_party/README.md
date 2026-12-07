# third_party

Programs the **Android APKs** tool runs, downloaded by:

```bash
pnpm third-party            # adb, a Java 21 runtime, jadx and apktool (skips what is already here)
pnpm third-party --force    # download again
pnpm third-party --only adb # just one (adb, jre, jadx, apktool)
```

Everything here except this file is git-ignored: the binaries are large (~150 MB per platform), differ per OS/CPU, and adb's license does not allow redistributing it. Versions are pinned in `scripts/fetch-third-party.mjs`.

The app looks in `third_party/bin/` before `PATH` and the usual install folders, so nothing has to be installed system-wide (no Homebrew or sudo).
