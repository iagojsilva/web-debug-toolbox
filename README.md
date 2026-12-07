# Web Debug Toolbox

A Linux desktop app (Tauri 2 + Rust + Angular + PrimeNG) that collects small tools for debugging web apps. See [`spec.md`](./spec.md) for the full specification.

## Prerequisites (Linux)

- Rust (stable) via rustup
- Node.js 20+ and pnpm
- Tauri's Linux system dependencies, for example on Debian/Ubuntu:
  ```bash
  sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
    libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
  ```
- Chrome or Chromium for the Angular tests (Karma runs ChromeHeadless; set `CHROME_BIN` if it isn't found)

## Run

```bash
pnpm install
pnpm tauri dev
```

## Test

```bash
pnpm test                    # Angular
cd src-tauri && cargo test   # Rust (unit + wiremock integration tests)
```

Tests always live in their own files, never inline: `foo.ts` → `foo.spec.ts`, and Rust `foo.rs` → `foo_tests.rs`, wired in with `#[cfg(test)] #[path = "foo_tests.rs"] mod tests;`. See [`CLAUDE.md`](./CLAUDE.md).

### If the first build fails

The code was written without being able to download dependencies, so it has not been compiled yet. Likely first-run issues:

- `cargo test` complains that `frontendDist ... doesn't exist`: run `pnpm build` once (it creates `dist/web-debug-toolbox/browser`).
- Angular reports `Can't bind to 'allowEmpty'` on `p-selectbutton`: delete that attribute (the handlers already ignore null).
- The splitter rejects the two `<ng-template #panel>` blocks: change them to `<ng-template pTemplate="panel">`.
- The Rust integration tests link Tauri, so they need the Linux system packages listed above.

## Add a tool

```bash
pnpm new-tool jwt-decoder            # frontend-only tool
pnpm new-tool port-scanner --native  # also creates a Rust module + example command
```

The script creates the tool's folder, registers it in `src/app/core/tool-registry.ts` and, with `--native`, wires the Rust module into `src-tauri/src/tools/mod.rs` and `lib.rs`. It finds where to insert by these marker comments, so don't delete them:

| File | Marker |
|---|---|
| `src/app/core/tool-registry.ts` | `// @tool-registry-end` |
| `src-tauri/src/tools/mod.rs` | `// @tool-modules-end` |
| `src-tauri/src/lib.rs` | `// @commands-end` |

## Layout

```
src/app/core/        tool registry, Tauri wrapper, settings
src/app/layout/      sidebar
src/app/tools/<id>/  one folder per tool (frontend)
src-tauri/src/app_core/  settings persistence, shared HTTP client (proxy, TLS, UA)
src-tauri/src/tools/ one module per tool (backend)
```

Settings are stored in `~/.config/dev.iago.webdebugtoolbox/settings.json`.

## Proxy tool

Start it, then click **Open browser**: Chrome/Chromium starts with its own profile, sends everything through the proxy (127.0.0.1:8888 by default) and accepts the proxy's certificates, so HTTPS is visible without installing anything. For another browser, set its HTTP/HTTPS proxy to `127.0.0.1:8888` and import the CA from `http://wdt.proxy/ca.crt` (or `~/.config/dev.iago.webdebugtoolbox/proxy-ca.pem`) as a trusted authority. The CA's private key stays in that folder (`proxy-ca-key.pem`); delete both files to get a new CA.

## Android APKs tool

It needs `adb`, a decompiler (`jadx` and/or `apktool`) and Java. The simplest way is to let the repo fetch them, with no Homebrew and no sudo:

```bash
pnpm third-party   # downloads adb, Java 21, jadx and apktool into third_party/ (git-ignored)
```

The app looks in `third_party/bin` first, then on `PATH` (so installed copies work too). To open folders in VS Code, install its `code` command (Command Palette → "Shell Command: Install 'code' command in PATH"); on macOS it falls back to `open -a "Visual Studio Code"`.

Plug the phone in with USB debugging on (or pair it under **Wireless debugging**), pick an app and click **Pull, decompile & open in VS Code**. Files go to `~/web-debug-toolbox/android/<package>/` (`apk/`, `jadx/`, `apktool/`).
