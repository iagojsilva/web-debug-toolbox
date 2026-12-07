# Web Debug Toolbox — Specification (v1)

> This spec is meant to be complete enough to implement without asking questions. When it says **MUST**, the requirement is mandatory. Anything not listed here is out of scope for v1.

## 1. Overview

**Web Debug Toolbox** is a Linux desktop app that collects small utilities for debugging web apps. New tools are added often, so the most important architectural goal is that **adding a tool is cheap, isolated and repeatable**.

Tools run with native access to the computer through a Rust backend, not the browser sandbox. That means no CORS limits and raw control over HTTP.

### 1.1 v1 scope
- An app shell with a sidebar listing the tools and a main area showing the selected tool.
- An app-wide **Settings** page with an HTTP proxy that is saved to disk.
- Tool #1: the **Request Repeater**.
- Tool #2: the **Proxy**, an intercepting HTTP(S) proxy for the browser (§8).
- Tool #3: the **Swapper**, which repeats a request with values taken from another one (§9).
- Tool #4: **Android APKs**, which pulls an app from an Android device over adb and decompiles it (§10).
- A **scaffold script** that creates new tools.
- **Automated tests**, run with `cargo test` and `pnpm test`.

### 1.2 Out of scope for v1
Windows and macOS builds, installers and packaging, saving results across restarts, run history, exporting results, HTTP methods other than GET, POST, PUT, PATCH, DELETE, HEAD and OPTIONS, a placeholder in headers, SOCKS or authenticated proxies, cookie jars, keyboard shortcuts, loading plugins at runtime, and the Proxy features listed in §8.8.

---

## 2. Tech Stack and Identity

| Item | Value |
|---|---|
| App name | `Web Debug Toolbox` |
| Bundle identifier | `dev.iago.webdebugtoolbox` |
| Target OS | Linux only (development run; no packaging in v1) |
| Shell | Tauri **2.x** |
| Backend | Rust stable, edition 2021 |
| Frontend | Angular (latest stable, ≥ 20): standalone components, signals, lazy-loaded routes |
| UI library | **PrimeNG** (version matching Angular), theme **Aura** via `@primeuix/themes`. **Light by default**; Dark and System (follow the OS) are selectable (`darkModeSelector: '.app-dark'`, see §4.3) |
| Icons | `primeicons` |
| Package manager | **pnpm** |
| Frontend tests | The Angular CLI's default test runner for the chosen Angular version |
| Rust tests | `cargo test`, using `wiremock` for HTTP integration tests |

### 2.1 Rust dependencies
`tauri` 2, `serde` + `serde_json`, `tokio` (features: `rt-multi-thread`, `macros`, `time`, `sync`), `futures`, `tokio-util` (for `CancellationToken`), `reqwest` (`default-features = false`, features: `rustls-tls`, `gzip`, `brotli`, `deflate`, `stream`), `url`, `percent-encoding`, `uuid` (`v4`), `thiserror`.
For the Proxy: `hyper` 1 (`server`, `http1`), `hyper-util` (`tokio`), `http-body-util`, `bytes`, `tokio-rustls` (`ring`, `tls12`, no default features), `rcgen` 0.13 (`crypto`, `pem`, `ring`), `ring`, `base64`, `flate2`, `brotli`, `time`; `tokio` also gets `net` and `io-util`.
Dev-dependencies: `wiremock`, `tokio` (`test-util`, `process`), `tempfile`.

### 2.2 Commands
| Command | Purpose |
|---|---|
| `pnpm install` | Install frontend dependencies |
| `pnpm tauri dev` | Run the app |
| `pnpm test` | Run the Angular tests |
| `cd src-tauri && cargo test` | Run the Rust tests |
| `pnpm new-tool <kebab-name> [--native]` | Scaffold a tool (§6) |

---

## 3. Project Structure

```
web-debug-toolbox/
├── package.json                          # includes "new-tool" script
├── scripts/
│   └── new-tool.mjs                      # scaffold script (§6)
├── src/                                  # Angular app
│   ├── app/
│   │   ├── app.component.ts|html|scss    # shell: sidebar + router-outlet
│   │   ├── app.config.ts                 # providers (router, PrimeNG, animations)
│   │   ├── app.routes.ts                 # routes built from TOOLS + /settings
│   │   ├── core/
│   │   │   ├── tool-definition.ts
│   │   │   ├── tool-registry.ts          # ← single list of all tools
│   │   │   ├── tauri.service.ts          # typed invoke / Channel wrapper
│   │   │   └── settings/
│   │   │       ├── settings.service.ts
│   │   │       ├── settings.models.ts
│   │   │       └── settings-page.component.ts|html|scss
│   │   ├── layout/sidebar/sidebar.component.ts|html|scss
│   │   └── tools/
│   │       ├── proxy/
│   │       │   ├── proxy.component.ts|html|scss
│   │       │   ├── proxy.service.ts            # state, start/stop, events
│   │       │   ├── proxy.models.ts
│   │       │   ├── proxy-history.ts            # pure history logic
│   │       │   ├── proxy-config.ts             # saved port/options
│   │       │   ├── proxy-detail/               # request/response pane + body viewer
│   │       │   └── *.spec.ts
│   │       ├── swapper/
│   │       │   ├── swapper.component.ts|html|scss
│   │       │   ├── swapper.service.ts          # slots, checks, fire
│   │       │   ├── swap-parts.ts               # pure: parts, matching, applying
│   │       │   ├── compare.ts, from-proxy.ts, swapper-persistence.ts
│   │       │   ├── swapper-result.component.ts
│   │       │   └── *.spec.ts
│   │       └── request-repeater/
│   │           ├── request-repeater.component.ts|html|scss
│   │           ├── request-repeater.service.ts      # state + run logic
│   │           ├── request-repeater.models.ts
│   │           ├── anomaly.ts                       # pure function (§7.7)
│   │           ├── result-detail/result-detail.component.ts|html|scss
│   │           └── *.spec.ts
│   └── styles.scss
└── src-tauri/
    ├── Cargo.toml
    ├── tauri.conf.json
    ├── capabilities/default.json
    ├── src/
    │   ├── main.rs
    │   ├── lib.rs                        # builder, .manage(), generate_handler!
    │   ├── error.rs                      # AppError
    │   ├── app_core/
    │   │   ├── mod.rs
    │   │   ├── settings.rs               # load/save settings.json + commands
    │   │   └── http.rs                   # shared reqwest client builder
    │   └── tools/
    │       ├── mod.rs
    │       ├── proxy/
    │       │   ├── mod.rs                # #[tauri::command] fns, ProxyState
    │       │   ├── models.rs
    │       │   ├── server.rs             # listener, CONNECT/TLS interception, forwarding
    │       │   ├── ca.rs                 # local CA + per-host certificates
    │       │   ├── capture.rs            # body recording and decoding for display
    │       │   ├── browser.rs            # "Open browser" (Chromium flags)
    │       │   └── *_tests.rs
    │       ├── swapper/
    │       │   ├── mod.rs                # swapper_send command
    │       │   ├── models.rs
    │       │   ├── sender.rs             # validate + send one request
    │       │   └── sender_tests.rs
    │       └── request_repeater/
    │           ├── mod.rs                # #[tauri::command] fns
    │           ├── models.rs
    │           └── runner.rs             # core logic, no Tauri types
    └── tests/
        ├── request_repeater.rs           # wiremock integration tests
        ├── proxy.rs                      # proxy integration tests (HTTP, HTTPS interception)
        └── swapper.rs                    # swapper_send integration tests (wiremock)
```

---

## 4. Application Shell

### 4.1 Layout
- The window opens centered on its monitor, leaving 10% of the monitor's work area free on every side (80% × 80%), but never smaller than its minimum of 960×600 nor larger than the work area. It is created hidden and shown once sized, so it does not flash at another size. (Wayland compositors choose the position themselves; the size still applies.) 1280×800 in `tauri.conf.json` is only a fallback when no monitor is found. Title: `Web Debug Toolbox`.
- **Left sidebar**, fixed at 240px, **hidden on first launch**; whether it is shown is remembered across restarts (webview `localStorage`, key `wdt.sidebarVisible`, read synchronously so it does not flicker):
  - While hidden it takes no space; a **Show sidebar** button (`pi pi-bars`) floats in the top-left corner of the main area. A **Hide sidebar** button (`pi pi-angle-double-left`) next to the app name hides it again. Hiding keeps the search text.
  - App name at the top.
  - A search input (`p-iconfield` + `pInputText`). It filters the tools by `name`, `description` and `keywords`, case-insensitively.
  - The tool list (icon + name), in registry order, with the active route highlighted. A tool's `description` is shown as its tooltip.
  - A **Settings** entry (gear icon, `pi pi-cog`) pinned to the bottom, which goes to `/settings`.
- **Main area**: `<router-outlet>`. Each tool page starts with a header showing the tool name and description.
- Routes:
  - `/` redirects to `/tools/<first tool id>`.
  - `/tools/:id` lazy-loads the tool's component.
  - `/settings` shows the Settings page.
  - Any unknown route redirects to `/`.

### 4.3 Theme
- Modes: **Light** (default), **Dark**, **System** (follows `prefers-color-scheme`, live).
- Chosen in Settings → Appearance (a `p-selectbutton`), or flipped with the sun/moon button next to the sidebar's Settings entry (switches to the opposite of what is shown).
- Applied immediately; kept in the webview's `localStorage` (key `wdt.theme`) and read synchronously at startup, so there is no flash. Not part of the saved settings file.
- The HTML preview keeps a white background in both themes, as pages expect.

### 4.2 State while navigating
Each tool keeps all its state (inputs, options, results, run status) in a service with `providedIn: 'root'`, using signals. Leaving a tool and coming back MUST keep its state. A run in progress MUST continue while the user is on another tool. Results and run status are **not** saved, so they are lost when the app closes. The Request Repeater's **form** (method, URL template, body, values, options, custom headers and the text-to-insert input) **is** saved in the webview's `localStorage` (key `wdt.repeater.form`) on every change and restored at startup; missing or invalid saved fields fall back to the defaults.

---

## 5. Settings (app-wide)

### 5.1 Model
```rust
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub proxy: ProxySettings,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ProxySettings {
    pub enabled: bool,   // default false
    pub url: String,     // default "http://127.0.0.1:8080"
}
```

### 5.2 Storage
- The settings are saved to `<app_config_dir>/settings.json` (`app.path().app_config_dir()`), written as pretty JSON. Create the directory if it is missing.
- If the file is missing or invalid, use the defaults. If it is invalid, also log a warning to stderr and do not crash.
- The settings are loaded once at startup into `SettingsState(RwLock<AppSettings>)`, which is registered with `.manage()`.

### 5.3 Commands
- `settings_get() -> Result<AppSettings, AppError>`
- `settings_set(settings: AppSettings) -> Result<AppSettings, AppError>`: validates, saves to disk, updates the state, and returns the saved value.

### 5.4 Validation
When `enabled` is true, `url` MUST parse as a URL with scheme `http` or `https`, a host, and a port. Otherwise return `AppError { kind: "validation", message }`.

### 5.5 UI (`/settings`)
- A "HTTP Proxy" panel with:
  - an **Enabled** toggle (`p-toggleswitch`),
  - a **Proxy URL** text input with placeholder `http://127.0.0.1:8080`,
  - help text: "All HTTP tools route traffic through this proxy. While enabled, invalid TLS certificates are accepted (needed for Burp/ZAP interception)."
- A **Save** button and a **Reset** button (Reset reverts to the last saved value). Show a success or error `p-toast` after saving.
- Changes take effect for any run started after saving. A run already in progress keeps the settings it started with.

### 5.6 Shared HTTP client (`app_core/http.rs`)
`build_client(opts: &ClientOptions, settings: &AppSettings) -> Result<reqwest::Client, AppError>` is the **only** place where a `reqwest::Client` is built. Every HTTP tool MUST use it. It applies:
- the timeout,
- the redirect policy (`Policy::limited(10)` when following, `Policy::none()` otherwise),
- `danger_accept_invalid_certs(opts.accept_invalid_certs || proxy.enabled)`,
- `Proxy::all(proxy.url)` when the proxy is enabled,
- the default User-Agent `WebDebugToolbox/<CARGO_PKG_VERSION>`,
- **no** cookie store.

---

## 6. Tool Extension Model

### 6.1 Frontend contract
```ts
// core/tool-definition.ts
export interface ToolDefinition {
  id: string;            // kebab-case, unique; used in route /tools/:id
  name: string;
  description: string;
  icon: string;          // primeicons class, e.g. 'pi pi-replay'
  keywords: string[];
  loadComponent: () => Promise<Type<unknown>>;
}
```
```ts
// core/tool-registry.ts
export const TOOLS: ToolDefinition[] = [
  {
    id: 'proxy',
    name: 'Proxy',
    description: 'Intercepting HTTP(S) proxy: browse through it and inspect every request and response',
    icon: 'pi pi-arrow-right-arrow-left',
    keywords: ['proxy', 'intercept', 'mitm', 'https', 'history', 'browser', 'traffic'],
    loadComponent: () => import('../tools/proxy/proxy.component').then(m => m.ProxyComponent),
  },
  {
    id: 'request-repeater',
    name: 'Request Repeater',
    description: 'Send an HTTP request for each value substituted into a URL template',
    icon: 'pi pi-replay',
    keywords: ['http', 'get', 'fuzz', 'repeat', 'request'],
    loadComponent: () =>
      import('../tools/request-repeater/request-repeater.component')
        .then(m => m.RequestRepeaterComponent),
  },
  // @tool-registry-end  (scaffold script inserts above this line)
];
```
The sidebar and the routes are both built from `TOOLS`, in that order (Proxy, Request Repeater, Swapper): the **Proxy** is first, so `/` opens it.

### 6.2 Backend contract
- Each tool that needs native access lives in `src-tauri/src/tools/<snake_name>/`.
- Command names follow `<short_tool_prefix>_<action>` (for example `repeater_run`).
- Commands return `Result<T, AppError>`:
  ```rust
  #[derive(Debug, thiserror::Error, Serialize)]
  #[serde(tag = "kind", content = "message", rename_all = "camelCase")]
  pub enum AppError {
      #[error("{0}")] Validation(String),
      #[error("{0}")] Io(String),
      #[error("{0}")] Http(String),
      #[error("{0}")] Internal(String),
  }
  ```
  On the frontend this arrives as `{ kind: 'validation' | 'io' | 'http' | 'internal', message: string }`.
- Core logic goes in plain functions (`runner.rs`) that take no Tauri types, so they can be tested directly.
- Marker comments that the scaffold script uses:
  - `tools/mod.rs`: `// @tool-modules-end`
  - `lib.rs` inside `generate_handler![...]`: `// @commands-end`

### 6.3 Scaffold script (`scripts/new-tool.mjs`)
Usage: `pnpm new-tool <kebab-name> [--native]`. It is plain Node with no extra dependencies.
1. Validates that the name matches `^[a-z][a-z0-9]*(-[a-z0-9]+)*$`. If not, it prints the reason and exits with code 1.
2. Fails with exit code 1 if `src/app/tools/<name>/` already exists.
3. Creates `src/app/tools/<name>/<name>.component.ts|html|scss`, `<name>.service.ts` (root-provided, holds one example signal) and `<name>.models.ts`. The component shows the tool header and a "TODO" placeholder.
4. Inserts a `ToolDefinition` entry above `// @tool-registry-end`, using Title Case of the name, `icon: 'pi pi-wrench'`, an empty `keywords` list and `description: 'TODO'`.
5. With `--native`:
   - creates `src-tauri/src/tools/<snake_name>/mod.rs` containing one example command `<snake_name>_ping() -> Result<String, AppError>`, which returns `"pong"`,
   - adds `pub mod <snake_name>;` above `// @tool-modules-end`,
   - adds `tools::<snake_name>::<snake_name>_ping,` above `// @commands-end`.
6. Prints the files it created and the next steps.

After the script runs, the app MUST compile and the new tool MUST appear in the sidebar with no manual edits.

### 6.4 Manual checklist (what the script automates)
1. Frontend folder. 2. Registry entry. 3. *(native)* Rust module. 4. `pub mod` line. 5. `generate_handler!` entry. 6. If the tool needs a Tauri plugin, add its permission to `capabilities/default.json` (always done by hand).

---

## 7. Tool #1 — Request Repeater

### 7.1 Purpose
Take a URL template (and, for methods with a body, a body) containing `[PLACEHOLDER]` and a list of values. Send one request per value, with the chosen method (**GET**, **POST**, **PUT**, **PATCH**, **DELETE**, **HEAD** or **OPTIONS**), with the value substituted into the URL and the body, and show every response.

The placeholder is **optional**. With no `[PLACEHOLDER]` in the URL or (methods with a body) the body, a run sends the request **once**, as written, and the values are ignored.

### 7.2 Inputs
| Field | Component | Rules |
|---|---|---|
| Method | `p-select` (8.5rem) before the URL: **GET** (default), **POST**, **PUT**, **PATCH**, **DELETE**, **HEAD**, **OPTIONS** | The methods with a body (POST, PUT, PATCH, DELETE) show the Body field; GET, HEAD and OPTIONS send none. |
| URL template | `pInputText` (single line, full width) | Required. May contain `[PLACEHOLDER]` (exact, case-sensitive); every occurrence is replaced. For methods with a body the placeholder may be in the body instead (a body placeholder does not count for GET, HEAD or OPTIONS). A **[PLACEHOLDER]** button next to it inserts the placeholder at the cursor, replacing any selected text (appends if the input was never focused). |
| Text to insert | `pInputText` (small, monospace) on a row under the URL, with an **Insert into URL** button (`pi pi-arrow-up`, disabled while the input is empty; Enter in the input does the same) | Free text kept at hand, e.g. `%2f%2e%2e%2f`. The button inserts it into the URL template at the cursor, replacing any selected text (appends if the URL input was never focused), and leaves the cursor after it. |
| Body (POST, PUT, PATCH, DELETE) | `pTextarea` (rows 6, monospace), with its own **[PLACEHOLDER]** insert button | Optional, at most 1 MiB. Every `[PLACEHOLDER]` is replaced. Values are URL-encoded in the body only when "URL-encode values" is on **and** the Content-Type is `application/x-www-form-urlencoded`; for any other Content-Type (JSON, XML…) they are inserted as-is. Without a `Content-Type` custom header, a non-empty body is sent with `Content-Type: application/x-www-form-urlencoded` (as `curl -d` does). A hint under the field states the Content-Type that will be sent and how values are inserted. An empty body sends none. The body is kept (but not sent) while GET, HEAD or OPTIONS is selected. |
| Values | `p-panel` (toggleable from its whole header) holding a `pTextarea` (rows 10, monospace) | One value per line, split on `\n` with any `\r` stripped. The header shows "N values" (after trim and empty-skip if those are on), plus "· not used (no [PLACEHOLDER])" while there is no placeholder. The panel is **folded while there is no placeholder and unfolds when one appears** (and folds again if it is removed); the user can still toggle it. |
| Options | `p-panel`, collapsible, collapsed by default; the whole header toggles it, and while collapsed it shows a one-line summary of the current options. Importing from cURL (or a request sent from the Proxy, §8.5) does not expand it. | See §7.3 |

Buttons: **Run** (`pi pi-play`) and **Cancel** (`pi pi-stop`, only visible while running). **Clear results** (`pi pi-trash`) is enabled when there are results and no run is active.

### 7.3 Options
| Option | Control | Default | Range / rules |
|---|---|---|---|
| Concurrency | `p-inputnumber` | 5 | 1–50 |
| Delay between requests (ms) | `p-inputnumber` | 0 | 0–60000. The minimum gap between the **start** of one request and the start of the next, across the whole run (not per worker). |
| Timeout per request (s) | `p-inputnumber` | 10 | 1–300 |
| URL-encode values | checkbox | **off** | Percent-encodes every byte that is not unreserved (`A-Z a-z 0-9 - . _ ~`). Off by default so values like `%2f%2e%2e%2f` are sent exactly as typed. With it off, a `#` in a value starts the URL fragment, and the fragment is never sent. |
| Trim values | checkbox | on | Trims whitespace at both ends of each line |
| Skip empty lines | checkbox | on | Applied after trimming |
| Follow redirects | checkbox | on | Up to 10 |
| Accept invalid TLS certificates | checkbox | off | When the proxy is enabled: shown checked and disabled, with the hint "Forced on while proxy is enabled" |
| Custom headers | editable list of key/value rows (add/remove) | empty | Header names must be valid HTTP tokens and values must not contain CR or LF. A `User-Agent` entry overrides the default UA. Rows with an empty key are ignored. |

Duplicate values are allowed and are each requested.

When the proxy is enabled, show a `p-tag` at the top of the tool reading "Via proxy: <url>".

### 7.4 Validation (frontend; the backend validates again)
Run is disabled and errors appear under their fields when any of these fail:
- the template is empty,
- the request body is larger than 1 MiB,
- the template with `[PLACEHOLDER]` replaced by `x` is not an absolute `http`/`https` URL,
- there is a placeholder but 0 values after processing — shown as a **warning** (orange, with an icon) under the values and as an icon in the Values header, even before anything is typed: "Add at least one value: each one replaces [PLACEHOLDER]",
- there is a placeholder and **more than 1,000** values ("Maximum 1,000 values per run"),
- any option is out of range, or a header is invalid,
- a run is already in progress (only one run at a time).

Not blocking: with **no** placeholder but some values, a warning under the URL reads "No [PLACEHOLDER] in the URL (or body): the N values are ignored and the request is sent once." With no placeholder and no values, nothing is shown and Run sends the request once. The backend applies the same rule: without a placeholder, `validate` returns a single request (index 0, empty value) and ignores the values, including the 1,000 limit. Its results table row shows "— (no placeholder)" as the value. The cURL import no longer warns about a missing placeholder.

### 7.5 Backend behaviour
Commands:
```rust
#[tauri::command]
async fn repeater_run(
    req: RepeaterRequest,
    on_event: tauri::ipc::Channel<RepeaterEvent>,
    state: State<'_, RepeaterState>,
    settings: State<'_, SettingsState>,
) -> Result<String /* run_id */, AppError>;

#[tauri::command]
fn repeater_cancel(run_id: String, state: State<'_, RepeaterState>) -> Result<(), AppError>;
```
`RepeaterState` holds `Mutex<Option<(String, CancellationToken)>>`, the single active run.

`repeater_run`:
1. Validates the request (same rules as §7.4). Returns `AppError::Validation` if any rule fails, or if a run is already active.
2. Takes a snapshot of the settings and builds the client with `app_core::http::build_client`.
3. Processes the values (trim, skip empty, encode) and builds the list of URLs, keeping each one's original index in the processed list.
4. Creates a `run_id` (uuid v4) and a token, stores them, and **returns the `run_id` immediately**. The work continues in a spawned tokio task.
5. In the task:
   - A dispatcher goes through the URLs in order. Before each dispatch it waits until `delay_ms` has passed since the previous dispatch. It also takes a semaphore permit, so at most `concurrency` requests are in flight.
   - On dispatch it sends `Started { index }`. On completion it sends `Finished { index, result }`.
   - On each request it attaches the custom headers (plus the default `Content-Type` for a request body, see §7.2) and sends the request with the chosen method, with the substituted body for methods with a body.
   - It reads the body as a stream. It counts **all** bytes for `size_bytes` but keeps only the first **1 MiB** (1,048,576 bytes), setting `truncated` if anything was dropped.
   - Body text: if the kept bytes are valid UTF-8, `body = Some(text)` and `is_binary = false`. Otherwise `body = None` and `is_binary = true`.
   - Network, TLS, timeout and redirect-limit failures give `status = None` and `error = Some(<readable message>)`.
   - On cancel: in-flight requests are dropped, and every request that has not finished gets a `Finished` event with `error = Some("cancelled")` and `cancelled = true`.
   - At the end it sends `Done { summary }` and clears the active run.
6. `repeater_cancel` with an unknown or finished `run_id` is a no-op that returns `Ok(())`.

Panics are not allowed. Every failure becomes a per-row error or an `AppError`.

### 7.6 Data contracts
```rust
#[derive(Deserialize)] #[serde(rename_all = "camelCase")]
pub struct RepeaterRequest {
    pub url_template: String,
    #[serde(default)] pub method: HttpMethod,             // "GET" (default) | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD" | "OPTIONS"
    #[serde(default)] pub body_template: Option<String>, // body; ignored for GET, HEAD, OPTIONS
    pub values: Vec<String>,          // raw lines; backend applies trim/skip/encode
    pub options: RepeaterOptions,
}

#[derive(Deserialize)] #[serde(rename_all = "camelCase")]
pub struct RepeaterOptions {
    pub concurrency: usize,           // 1..=50
    pub delay_ms: u64,                // 0..=60000
    pub timeout_secs: u64,            // 1..=300
    pub url_encode: bool,
    pub trim_values: bool,
    pub skip_empty: bool,
    pub follow_redirects: bool,
    pub accept_invalid_certs: bool,
    pub headers: Vec<HeaderPair>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct HeaderPair { pub name: String, pub value: String }

#[derive(Serialize, Clone)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum RepeaterEvent {
    Started  { index: usize },
    Finished { index: usize, result: RepeaterResult },
    Done     { summary: RunSummary },
}

#[derive(Serialize, Clone)] #[serde(rename_all = "camelCase")]
pub struct RepeaterResult {
    pub value: String,                // processed value before URL-encoding
    pub method: String,               // the method sent, e.g. "PUT"
    pub url: String,                  // URL actually requested
    pub request_body: Option<String>, // body actually sent (methods with a body), after substitution
    pub final_url: Option<String>,    // after redirects
    pub status: Option<u16>,
    pub duration_ms: u64,             // dispatch → body fully read
    pub size_bytes: Option<u64>,      // full body size
    pub content_type: Option<String>,
    pub request_headers: Vec<HeaderPair>,  // incl. User-Agent actually sent
    pub response_headers: Vec<HeaderPair>,
    pub body: Option<String>,         // ≤ 1 MiB, UTF-8 only
    pub is_binary: bool,
    pub truncated: bool,
    pub error: Option<String>,
    pub cancelled: bool,
}

#[derive(Serialize, Clone)] #[serde(rename_all = "camelCase")]
pub struct RunSummary {
    pub total: usize, pub ok: usize,  // ok = got any HTTP status
    pub errors: usize, pub cancelled: usize, pub duration_ms: u64,
}
```
`request-repeater.models.ts` mirrors these types exactly, in camelCase.

### 7.7 Results UI
Layout under the inputs: a **resizable horizontal split** (`p-splitter`). The results table is on the left (default 60%) and the detail pane is on the right (40%). The detail pane shows "Select a row" until a row is clicked.

**Summary bar** above the table: a `p-progressbar` (completed / total), then counters for 2xx / 3xx / 4xx / 5xx / errors / cancelled, and the total elapsed time when the run is done.

**Table** (`p-table`, scrollable, single row selection, sortable columns; rows start in input order):

| Column | Content |
|---|---|
| # | 1-based index |
| Value | Processed value, monospace, ellipsis with the full text in a tooltip |
| Status | `p-tag` colored by class: 2xx success, 3xx info, 4xx warn, 5xx danger, error/cancelled secondary (shows "ERR" or "CANCELLED") |
| Time | `duration_ms` + " ms" |
| Size | Human-readable (B / KB / MB), with a "+" suffix if truncated |
| Content-Type | Without parameters (part before `;`) |
| Final URL | Ellipsis + tooltip |

Rows that are pending show a `p-progressspinner` (small) in the Status cell.

**Status filter**: a `p-selectbutton` with the options All / 2xx / 3xx / 4xx / 5xx / Errors / Anomalies.

**Anomaly highlighting** (pure function `computeAnomalies(results): Set<index>` in `anomaly.ts`, recomputed whenever a result arrives):
- Consider only finished, non-cancelled rows.
- `modeStatus` = the most frequent status among rows that have a status (ties go to the lowest code).
- `medianSize` = the median `size_bytes` of the rows whose status equals `modeStatus`.
- A row is an **anomaly** if it has an error, **or** its status ≠ `modeStatus`, **or** `|size − medianSize| > 5% of medianSize`. When `medianSize` is 0, any size other than 0 counts.
- Do not flag anything until at least 3 rows have finished.
- Anomalous rows get a colored left border (amber) and a `pi pi-exclamation-triangle` icon in the # column.

**Detail pane** (`result-detail` component), with tabs (`p-tabs`):
1. **Request**: `<METHOD> <url>`, the final URL if different, the request headers table, and for methods with a body the request body that was sent.
2. **Response headers**: a key/value table.
3. **Body**: a view selector (`p-selectbutton`) with the views below. The default is Pretty JSON if available, otherwise HTML if available, otherwise Raw.
   - **Pretty JSON**: available when the content type contains `json` or the body parses as JSON. Shows `JSON.stringify(parsed, null, 2)` in a monospace `<pre>`.
   - **HTML preview**: available when the content type contains `text/html`. Renders in an `<iframe sandbox="">` (no scripts, no forms, no same-origin) using `srcdoc`. The script MUST inject `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src data:">` at the start of the document so the preview makes no network requests.
   - **Raw**: always available. Monospace `<pre>` with wrapping.
   - If `is_binary`: show "Binary content (N bytes) — not displayed" in place of the views.
   - If `truncated`: show a warning banner, "Body truncated to 1 MiB for display."
   - A **Copy** button copies the current view's text (not available for the HTML preview, where it copies the raw HTML).
4. If `error`: show it in a `p-message` (severity error) above the tabs.

### 7.8 Acceptance criteria
- [ ] A URL without `[PLACEHOLDER]` and no values runs one request, with the Values panel folded and no warning.
- [ ] A URL without `[PLACEHOLDER]` but with values shows the warning "No [PLACEHOLDER] in the URL: the N values are ignored and the request is sent once." and still runs one request.
- [ ] A URL with `[PLACEHOLDER]` and no values shows the "Add at least one value" warning and keeps Run disabled.
- [ ] More than 1,000 values shows an error and keeps Run disabled.
- [ ] With 3 values, exactly 3 GETs are sent, each to the correct substituted and encoded URL. With encoding on, `a b/c` becomes `a%20b%2Fc`.
- [ ] Results appear one at a time during the run, and the progress bar updates.
- [ ] Concurrency 2 means no more than 2 requests are ever in flight at once (checked in a test).
- [ ] With delay 200 ms and 5 values, request starts are at least 200 ms apart (checked in a test).
- [ ] A timeout or connection refusal shows as an error row and the rest of the run continues.
- [ ] Cancel stops the run within about 1 s. The remaining rows show CANCELLED and the summary counts them.
- [ ] Switching to Settings and back keeps the inputs and results, and an active run keeps going.
- [ ] With the proxy enabled, traffic goes through the proxy and self-signed certificates are accepted.
- [ ] JSON bodies are pretty-printed. HTML shows as a sandboxed preview that makes no network requests. Binary bodies are not displayed.
- [ ] Rows whose status or size differs from the majority are highlighted, and the Anomalies filter shows exactly those rows.

---

## 8. Tool #2 — Proxy

### 8.1 Purpose
An intercepting proxy, like Burp's Proxy history: the browser sends its traffic through the app, which forwards it unchanged and lists every request and response, HTTPS included. v1 only **observes**: nothing is paused, edited or replayed.

### 8.2 How it works
- Listens on **127.0.0.1** only (never on other interfaces), port **8888** by default (8080 is left free for Burp/ZAP, which is the default of the app-wide upstream proxy in §5).
- **Plain HTTP**: requests in absolute form (`GET http://host/path`) are forwarded.
- **HTTPS**: `CONNECT host:port` is answered `200`; if the browser then starts a TLS handshake, the proxy completes it with a certificate for `host` signed by its own CA, reads the HTTP/1.1 requests inside (`https://host[:port]/path`) and forwards them. A tunnel that does not start with TLS is read as plain HTTP. Only HTTP/1.1 is offered to the browser (ALPN `http/1.1`).
- **Forwarding** uses `app_core::http::client_builder` (so the app-wide upstream proxy in Settings applies) with: no redirects followed (the browser gets the 3xx), no automatic decompression (bodies are passed on byte for byte), no cookie store, 15 s connect timeout, 1 h total timeout. Hop-by-hop headers (`Connection` and the headers it names, `Keep-Alive`, `Proxy-Connection`, `Proxy-Authenticate`, `Proxy-Authorization`, `TE`, `Trailer`, `Transfer-Encoding`, `Upgrade`) are dropped in both directions, and `Host` on requests (set from the URL). Upstream certificates are verified unless **Accept invalid upstream certificates** is on.
- The request body is read fully before forwarding. The response body is **streamed** to the browser while its first 4 MiB are recorded; the exchange is reported when the body ends.
- Errors answer the browser with a short `text/plain` page starting with "Web Debug Toolbox proxy:": `502` when the upstream cannot be reached (including invalid upstream certificates), `501` for `Upgrade` requests (WebSockets are not supported yet), `400` for an unreadable request body.
- **The proxy's own pages** (not recorded): requests to `http://wdt.proxy/` or to the proxy's own address get an info page, and `/ca.crt` (or `/cert`) on them downloads the CA certificate.
- **Scope**: a list of host patterns (§8.5). When it is not empty, only requests whose host matches a pattern are recorded and reported; every other request is still forwarded exactly the same way, just not recorded (no events, no body capture, no id used). Changes apply to the running proxy at once.
- If the app-wide upstream proxy points at this proxy (a loopback host and the same port), starting fails with a validation error, since requests would loop.

### 8.3 Certificate authority
- Created on first use in the app config dir: `proxy-ca.pem` (certificate) and `proxy-ca-key.pem` (private key, mode `0600`). Reused afterwards; invalid or unreadable files are replaced by a new CA. ECDSA P-256, CN "Web Debug Toolbox Proxy CA", valid 10 years, CA with path length 0.
- Host certificates: SAN = the CONNECT host (DNS name or IP), valid 1 year, signed by the CA, all sharing one key generated at startup; cached per host (cache emptied past 1,000 hosts). The chain sent is host certificate + CA.
- **Open browser** avoids installing the CA: it starts the first Chromium-based browser found on `PATH` (`google-chrome`, `google-chrome-stable`, `chromium`, `chromium-browser`, `brave-browser`, `microsoft-edge`) with its own profile (`proxy-browser-profile` in the app config dir, kept between launches) and the flags `--proxy-server=http://127.0.0.1:<port>`, `--proxy-bypass-list=<-loopback>` (so localhost goes through the proxy too), `--ignore-certificate-errors-spki-list=<base64 SHA-256 of the CA public key>`, `--no-first-run`, `--no-default-browser-check`, opening `http://wdt.proxy/`. It needs the proxy to be running; without a browser it fails with a message explaining the manual setup.
- Any other browser: set its HTTP and HTTPS proxy to `127.0.0.1:<port>` and import the CA (from `http://wdt.proxy/ca.crt` or the file path shown in the UI) as a trusted authority.

### 8.4 Commands and events
```rust
#[tauri::command] fn proxy_status(state) -> ProxyStatus
#[tauri::command] async fn proxy_start(config: ProxyConfig, on_event: Channel<ProxyEvent>, ...) -> Result<ProxyStatus, AppError>
#[tauri::command] fn proxy_stop(state) -> ProxyStatus            // closes the listener and open connections
#[tauri::command] fn proxy_attach(on_event: Channel<ProxyEvent>, state) -> ProxyStatus  // after a webview reload
#[tauri::command] fn proxy_open_browser(state) -> Result<String, AppError>  // browser file name
#[tauri::command] fn proxy_set_scope(scope: Vec<String>, state) -> Result<Vec<String>, AppError> // normalized; live

#[serde(rename_all = "camelCase", default)]
pub struct ProxyConfig { pub port: u16 /* 8888 */, pub accept_invalid_certs: bool /* false */, pub scope: Vec<String> /* [] */ }
pub struct ProxyStatus { pub running: bool, pub port: Option<u16>, pub ca_cert_path: Option<String> }

pub struct CapturedBody {
    pub size_bytes: u64,            // on the wire (still compressed)
    pub text: Option<String>,       // after Content-Encoding (gzip, x-gzip, deflate, br), ≤ 1 MiB, UTF-8
    pub is_binary: bool,            // by Content-Type (image/* except SVG, audio/*, video/*, font/*, octet-stream, pdf, zip…) or NUL/invalid UTF-8
    pub truncated: bool,
    pub decoded_from: Option<String>,
    pub decode_error: Option<String>, // e.g. zstd, which is not decoded
}
pub struct CapturedRequest { pub id: u64 /* from 1 per start */, pub started_at: u64 /* unix ms */,
    pub method: String, pub url: String, pub headers: Vec<HeaderPair>, pub body: CapturedBody }
pub struct CapturedResponse { pub status: u16, pub headers: Vec<HeaderPair>, pub body: CapturedBody, pub duration_ms: u64 }

#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ProxyEvent {
    Request { request: CapturedRequest },          // before forwarding
    Response { id: u64, response: CapturedResponse }, // body fully forwarded
    Failed { id: u64, error: String, duration_ms: u64, response: Option<CapturedResponse> },
}
```
`Failed` carries the response when the failure happened while streaming its body (upstream error, or the browser closed the connection early). A body that stops exactly at its `Content-Length`, and HEAD/204/304/1xx responses, count as complete.

### 8.5 UI
- Header (name, description) and, when the app-wide proxy is on, a warning tag "Forwarding via <url>".
- Controls: **Port** (`p-inputnumber`, 1–65535, no grouping), **Accept invalid upstream certificates** (checkbox), both disabled while running; a state tag ("Stopped" / "Listening on 127.0.0.1:<port>"); **Start** / **Stop**; **Open browser** while running. Errors (port in use, loop, no browser…) show in a closable message. A hint explains the manual setup with `http://wdt.proxy/ca.crt` and the CA file path (with a copy button).
- **Scope row** under the controls: "Scope", one removable chip per pattern (or "All hosts. Right-click a request to limit recording to its host." when empty), an input "Add host, e.g. *.example.com" (Enter or the + button adds it; invalid input shows an error and stays in the field) and **Clear scope** when not empty.
  - Patterns are host names, IPs (`[::1]` for IPv6) or globs where `*` matches any characters, dots included (`*.example.com` matches `a.example.com` and `a.b.example.com` but not `example.com`). Input is lower-cased and a scheme, path and port are stripped (`https://Shop.test:8443/cart` → `shop.test`); empty, all-`*`/`.` or other characters are rejected; duplicates are ignored; at most 200 patterns. Frontend (`proxy-scope.ts`) and backend (`scope.rs`) apply the same rules.
  - **Right-click a history row** for a context menu: **Send to Repeater** (below), **Send to Swapper as A** / **as B** (§9; " (replace)" is appended when that slot is filled), "Add <host> to scope", "Add <domain> and subdomains to scope", which adds both `<domain>` and `*.<domain>` (for names with a dot, not IPs; the domain is the parent of the host, or the host itself when it has two labels: `api.example.com` → `example.com` + `*.example.com`), each disabled when already in scope; "Remove <pattern> from scope" for every scope pattern matching the host; and "Copy URL".
  - With a scope, the table also hides earlier entries whose host is out of scope (they are not deleted; clearing the scope shows them again) and the toolbar says "(N out of scope hidden)".
- **Send to Repeater** (`send-to-repeater.ts`) loads the request into the Request Repeater's form the same way a cURL import does (URL as the template, method, body, headers as custom headers; options untouched; values kept) and navigates to `/tools/request-repeater`, where an info message (warn when there are warnings, closable) says "Loaded <METHOD> <url> from the Proxy." and lists the warnings. Conversion rules:
  - Methods the repeater does not have (e.g. TRACE, CONNECT) become POST with a body, GET without, with a warning.
  - The body is the decoded text for methods with a body; dropped with a warning for GET/HEAD/OPTIONS, binary or undecodable bodies; "cut to 1 MiB" is noted. When the body was decoded from a Content-Encoding, that header is dropped (warning).
  - Dropped headers: `Connection`, `Keep-Alive`, `Proxy-Connection`, `Proxy-Authorization`, `TE`, `Trailer`, `Transfer-Encoding`, `Upgrade`, `Content-Length`, `Host` when it equals the URL's host, and `Accept-Encoding` (warning: the repeater's client negotiates and decompresses itself).
  - While the repeater is running nothing is changed and the Proxy shows "The Request Repeater is running; wait for it to finish or cancel it first".
- Port, the checkbox and the scope are saved in `localStorage` (key `wdt.proxy.config`) and sent with `proxy_start`; scope changes are also sent at once with `proxy_set_scope`. Invalid saved values fall back to the defaults (invalid scope patterns are dropped).
- History: a filter input (case-insensitive; every space-separated word must appear in the method, URL, status or error), "N requests" / "N of M requests", and **Clear**. A `p-splitter` (60/40) holds the table and the detail pane.
- Table columns: # (keeps increasing across restarts and clears), Time (when the request arrived, `hh:mm:ss` 24 h in Brazil time, `America/Sao_Paulo`), Method, Host, Path (path + query; tooltip with the full URL or the error), Status (tag: `…` pending, the code, or `ERR`; 2xx success, 3xx info, 4xx warn, 5xx and failures danger), Duration. Failed rows are red. Media type and size are in the detail pane. At most **5,000** entries are kept; the oldest are dropped.
- Order: **newest first** by default; clicking the # header toggles oldest first (and scrolls to the top). The table always uses virtual scrolling, and a new request never moves the view: scrolled to the top, newest first, the list follows the live traffic; scrolled down, the rows being looked at stay where they are.
- Stopping the proxy closes its open connections and HTTPS tunnels, so nothing is recorded after Stop; requests still waiting for their response are marked failed ("Proxy stopped before the response arrived").
- Detail pane: **Request** and **Response** tabs (Response selected when there is one): first line (`METHOD URL`, `HTTP status · time`), headers table, body. Bodies get the same views as the repeater (Pretty JSON / sandboxed HTML preview without network / Raw), size, "gzip-decoded", "cut to 1 MiB", and a Copy button; binary or undecodable bodies show a note instead.
- The history lives in the root service: kept while navigating, lost when the app closes. The proxy keeps running while on other tools. After a webview reload the service asks `proxy_status` and, if the proxy is running, re-subscribes with `proxy_attach`.

### 8.6 Validation
Port 1–65535 (frontend and serde); scope patterns (§8.5); "Port N is already in use"; "The proxy is already running"; the upstream loop check (§8.2).

### 8.7 Acceptance criteria
- [ ] With the proxy started and **Open browser**, browsing to an HTTPS site works without certificate warnings and every request appears with its response.
- [ ] Compressed responses reach the browser intact and show decoded in the detail pane.
- [ ] An unreachable host gives the browser a 502 page and a red row with the error.
- [ ] Stopping the proxy closes the port; starting again keeps the history.
- [ ] Right-click a request → **Send to Repeater** opens the repeater with that request's method, URL, headers and body.
- [ ] Right-click a request → "Add <host> to scope": from then on only that host's requests appear, while other sites keep working in the browser.

### 8.8 Not in v1
Pausing and editing requests (intercept), match-and-replace, WebSockets, HTTP/2 to the browser, scope rules on paths/ports/schemes or exclusions, saving or exporting the history, listening on other interfaces, client certificates.

---

## 9. Tool #3 — Swapper

### 9.1 Purpose
Repeat a request with some of its values taken from another request, typically to test access control: take Alice's request, put Bob's session cookie (or CSRF token, user id…) into it, fire it, and compare the response with Alice's unchanged one.

### 9.2 Slots
- Two slots, **A** and **B**, both required. They are filled from the Proxy: right-click a history row → **Send to Swapper as A** / **as B**. The Proxy stays open (so the other slot can be filled) and shows "Sent <METHOD> <path> to the Swapper as A. Now right-click another request → Send to Swapper as B." (or "Both slots are filled.") with an **Open Swapper** button.
- A captured request becomes a slot as is: method, URL, headers, and the body text. A binary or undecodable body is not kept and the slot says why; a body cut to 1 MiB is kept and noted. When the body was decoded from a Content-Encoding, that header is dropped.
- Each slot card shows `METHOD URL`, "N headers · N cookies · body N B", a **Repeat this one** radio (the **base**; A by default, highlighted) and a clear button. The other slot gives the values.
- Slots, base, checked rows and options are saved in `localStorage` (key `wdt.swapper`; dropped silently if too large). Changing a slot or the base clears the checked rows and the last results.

### 9.3 Swappable values (`swap-parts.ts`)
Each request is split into parts, matched between base and other by kind + name + occurrence (the 2nd `tag` query parameter matches the 2nd `tag`):
- **Path segments**: by position (`segment 1`, `segment 2`…; empty segments skipped). Only positions present in both requests are offered.
- **Query parameters**: raw (still percent-encoded) `name=value` pairs; a pair without `=` stays without one.
- **Cookies**: from the `Cookie` header(s), split on `;`.
- **Headers**: matched case-insensitively; not offered: `Cookie` (see cookies), `Host`, `Content-Length`, `Accept-Encoding` and connection-level headers (`Connection`, `Keep-Alive`, `Proxy-Connection`, `Proxy-Authorization`, `TE`, `Trailer`, `Transfer-Encoding`, `Upgrade`).
- **Body fields**: form-encoded bodies (by Content-Type) as raw pairs; JSON object bodies by top-level key (the value shown is its JSON text). Other bodies have no fields.

Each row has a state: **differs** (both have it, different values), **same** (identical), **add** (only in the other request: checking it adds it) and **remove** (only in the base: checking it removes it).

### 9.4 Applying (`applySwaps`)
The fired request is the base with the checked rows applied: differs/same take the other's value, add appends the other's part after the existing ones of that kind, remove drops the base's. The method is the base's. Everything of a kind with nothing checked is left byte for byte as it was (the URL is only rebuilt when a path or query row is checked; the hash is kept). Cookies are rebuilt into one `Cookie` header where the first one was (appended when the base had none; removed when no cookie is left). A JSON body is re-serialized compactly when a body row is checked; a form value goes into JSON as its decoded string, and a JSON value into a form as its string (strings) or JSON text, percent-encoded.

### 9.5 UI
- Slot cards side by side (stacked below 900px).
- When both slots are filled: "Values from **B** to put into **A**", "N selected", **Hide identical (N)** (on by default; checked identical rows stay visible), **Select all differing**, **Clear**. A table grouped by kind (Path segments, Query parameters, Cookies, Headers, Body fields) with a checkbox, name, base value, other value (— when missing) and a state tag whose tooltip says what checking does. Clicking a row toggles it.
- **Follow redirects** (off) and **Accept invalid certificates** (off), and **Fire**. A collapsed **Request to fire** panel shows the swapped request as HTTP text.
- **Fire** sends the swapped request and the unchanged base in parallel (`swapper_send` twice) and shows a verdict, then both responses side by side ("A unchanged (base)" / "A with B's values"): status tag, time, size, errors, and **Body** (the Proxy's body viewer) / **Headers** tabs (with the final URL). Verdicts: either failed (error); "Status differs: X (base) vs Y (swapped)." (warn); same status and identical bodies, "the swap made no visible difference" (info); same status, different bodies with both sizes (success).

### 9.6 Backend (`tools/swapper`)
```rust
#[tauri::command] async fn swapper_send(request: SwapperRequest, settings) -> Result<SwapperResult, AppError>

#[serde(rename_all = "camelCase")]
pub struct SwapperRequest { pub method: String, pub url: String, pub headers: Vec<HeaderPair>, pub body: Option<String>,
    #[serde(default)] pub follow_redirects: bool, #[serde(default)] pub accept_invalid_certs: bool }
pub struct SwapperResult { pub response: Option<CapturedResponse>, pub final_url: Option<String>,
    pub error: Option<String>, pub sent_headers: Vec<HeaderPair>, pub duration_ms: u64 }
```
- Validation: any valid method token; absolute http(s) URL; valid header names and values; body ≤ 4 MiB.
- Dropped before sending: connection-level headers, `Content-Length`, `Accept-Encoding` (so the client decompresses for display), and `Host` when it equals the URL's host (a different `Host` is sent). The default User-Agent is added only when none is given. Headers keep their order and duplicates.
- Client: `client_builder` (app-wide proxy applies), 30 s timeout, redirects per option; network errors come back in `error`, not as `Err`. The response body is recorded and decoded like the Proxy's (`capture.rs`: 4 MiB recorded, 1 MiB text).

### 9.7 Not in v1
More than two slots, editing a slot's request by hand, importing a slot from cURL or raw HTTP, nested JSON fields, multipart bodies, a diff view of the two bodies, fire history.

---

## 10. Tool #4 — Android APKs

### 10.1 Purpose
Get an Android app's code onto the computer to read it: connect to a device with adb (USB or Wi-Fi pairing), list its installed apps, copy an app's APKs (base + splits) to a folder, decompile them with **jadx** (Java) or **apktool** (smali + decoded resources), and open the result in VS Code. It replaces the old `apk-debug-tools` Makefile flow (`apktool d`, then edit).

### 10.2 External programs
Looked up first in the repository's `third_party/bin` (filled by `pnpm third-party`, below), then on `PATH` and in the usual install folders, because an app started from the desktop gets a short `PATH`: `$ANDROID_HOME/platform-tools`, `$ANDROID_SDK_ROOT/platform-tools`, `~/Android/Sdk/platform-tools`, `~/Library/Android/sdk/platform-tools`, `~/.local/bin`, `/opt/homebrew/bin`, `/usr/local/bin`, `/usr/bin`, `/bin`, `/snap/bin`, `/usr/share/code/bin` and VS Code's macOS `bin` folder. The same list is the `PATH` of every program run.
- `adb` (required), `jadx`, `apktool` (or an `apktool.jar` path run with `java -jar`), `code`/`codium`/`code-insiders`. On macOS without `code`, `open -a "Visual Studio Code"` is used.
- The page shows a tag per program (found, with its path as tooltip, or missing, with an install hint). **Refresh** looks for them again.
- `pnpm third-party` (`scripts/fetch-third-party.mjs`, plain Node + `unzip`/`tar`) downloads pinned versions for the current macOS/Linux arm64/x64 machine into the git-ignored `third_party/`: Android platform-tools (latest, from Google), a Java 21 JRE (Temurin, from Adoptium), jadx and apktool.jar (GitHub releases), and writes `third_party/bin/{adb,java,jadx,apktool}` wrappers (jadx and apktool run on the downloaded JRE). It skips what is already there; `--force` downloads again and `--only a,b` limits it. Binaries are not committed: ~150 MB per platform, and adb may not be redistributed.

### 10.3 Commands (`tools/android_apk`)
```rust
android_tools() -> ToolPaths                                   // adb, apktool, jadx, java, vscode, defaultOutputDir
android_devices() -> Result<Vec<AdbDevice>, AppError>          // adb devices -l
android_pair(address, code) -> Result<String, AppError>        // adb pair IP:port code
android_connect(address) -> Result<String, AppError>           // adb connect IP:port
android_disconnect(serial) -> Result<String, AppError>
android_packages(serial) -> Result<Vec<AndroidPackage>, AppError> // pm list packages -f, and -3 to mark user apps
android_pull(serial, package, output_dir) -> Result<PullResult, AppError>
android_decompile(request: DecompileRequest) -> Result<DecompileResult, AppError>
android_open_vscode(path) -> Result<String, AppError>
android_reveal(path) -> Result<(), AppError>                   // xdg-open / open
```
- Validation: package names are Java package names only (they reach the device shell); serials have no spaces, quotes or `$` and do not start with `-`; addresses are `host:port`; pairing codes are 6–10 digits.
- `adb pair` and `adb connect` exit 0 on failure too, so success is read from their text. adb errors are passed on with a hint (unauthorized → accept the prompt on the phone; offline; device gone).
- **Pull**: `pm path <package>` (base first, then the splits in the device's order), `dumpsys package` for `versionName`, then `adb pull` each into `<output_dir>/<package>/apk/` (`~` expanded; default `~/web-debug-toolbox/android`). The `.apk` files pulled before are deleted first, so splits of an older version do not mix in; nothing else in the folder is touched.
- **Decompile** into `<app>/jadx` or `<app>/apktool`: `jadx -d <out> base.apk [feature splits]` (config splits `split_config.*` only hold resources/ABI libraries and are left out); `apktool d -f -o <out> base.apk`. A non-zero exit that still wrote output (jadx "finished with errors") is a success with `withErrors`; otherwise it is an error with the end of the output. The last 20,000 characters of output are returned as the log. Timeouts: 30 s for adb queries, 90 s for device shell commands, 20 min per pull, 60 min for decompiling.

### 10.5 Rebuild, patch and install

After decompiling with **apktool** (not jadx), the app can rebuild the app and put it back on the device, to intercept its HTTPS traffic:
- **Add network security config** toggle (on by default): before rebuilding, writes `res/xml/nsc_webdebugtoolbox.xml` into the apktool folder (trust-anchors for `system` and `user` CAs, `overridePins="true"`, cleartext allowed) and sets `android:networkSecurityConfig` on `<application>` in `AndroidManifest.xml`, replacing any existing value (HTTP Toolkit's guide). This makes the app trust a user-installed proxy CA.
- **Rebuild APK**: `apktool b -f -o <app>/rebuilt/rebuilt.unsigned.apk <app>/apktool`, then signs with uber-apk-signer (`--apks … --out <app>/rebuilt --allowResign`, embedded debug key, zipalign), giving `…-aligned-debugSigned.apk`. A non-zero apktool exit, or no signed APK, is an error with the end of the log. The `rebuilt/` folder is cleared first.
- **Rebuild** also re-signs the app's splits (from `apk/`) with the same debug key, so a split app keeps its splits. **Install on device**: `adb install-multiple -r -d <base> <splits…>` for a split app, else `adb install`. A re-signed build cannot replace the original (different signature), so **Uninstall original first** (off by default, erases the app's data) runs `adb uninstall <package>` before installing; without it, a signature conflict returns a message pointing at that option. A missing-split error asks the user to pull again and rebuild.
- **Rebuild & install** chains the two. `android_rebuild` / `android_install` commands; the toggle and the reinstall choice are saved in `localStorage`.

Commands added: `android_rebuild(request) -> RebuildResult`, `android_install(request) -> String`. uber-apk-signer is found like the other tools (`third_party/bin` first).

### 10.6 Decompiled apps on disk
`android_decompiled(output_dir) -> Vec<DecompiledApp>` scans the output folder (empty = the default) for `<output_dir>/<package>/apktool` folders that hold an `AndroidManifest.xml`, so an app decompiled in an earlier session can be rebuilt without pulling it again. Each entry reports the package (folder name), `appDir`, `apktoolDir`, the pulled `splitCount` (base excluded), `hasApks`, whether the manifest already references the injected network config (`networkConfigAdded`), and whether a signed base APK is already in `rebuilt/` (`rebuilt`). Jadx-only folders (no apktool manifest) are skipped; a missing output folder returns an empty list. The listing refreshes on init, on Refresh, and after a disk rebuild. In the UI a **Decompiled on disk** card (left column) lists each app with **Rebuild APK** and **Rebuild & install** (install needs a usable device); these reuse `android_rebuild` / `android_install` with the app's `appDir` and the current network-config / reinstall choices.

### 10.4 UI
- Left: **Devices** (refresh; USB/Wi-Fi icon, model, state tag; hint for unusable states; disconnect for Wi-Fi devices) with a folded **Wireless debugging** panel (steps, Pair: IP:port + code, Connect: IP:port, prefilled with the pairing IP). The first usable device is selected. **Apps**: filter (every word, case-insensitive), **System apps** checkbox (off), "N of M", click to select.
- Right: the selected app, **Output folder**, **Decompiler** (jadx default / apktool, with an apktool.jar field when no `apktool` command), **Pull, decompile & open in VS Code**, and the three steps as separate buttons. Results: the pulled files (sizes, version, show in folder, copy path) and the decompile (time, "with errors", show in folder, open in VS Code, the log).
- Output folder, decompiler, apktool.jar and System apps are saved in `localStorage` (key `wdt.android`). Devices, apps and results live in the root service.

---

## 11. Testing Requirements (Definition of Done)
`cargo test` and `pnpm test` MUST both pass.

**Rust unit tests** (`runner.rs`, `settings.rs`, `http.rs`):
- placeholder substitution, including multiple occurrences
- percent-encoding of special characters and UTF-8
- trim and skip-empty handling
- every validation rule in §7.4 and §5.4
- settings fall back to defaults when the file is missing or invalid, and a save followed by a load gives back the same settings (using a temp dir)

**Rust integration tests** (`tests/request_repeater.rs`, using `wiremock`; the runner is called directly through a callback or mpsc sink rather than a Tauri `Channel`. Design `runner.rs` so the event sink is generic):
- results for 200 / 404 / 500
- redirects are followed and `final_url` is set
- a timeout produces an error row
- the concurrency limit holds (the mock tracks concurrent hits through its response delay)
- the delay spacing holds
- cancel marks the remaining rows as cancelled
- a body larger than 1 MiB is truncated with the correct `size_bytes`
- custom headers and the default User-Agent are sent

**Angular tests:**
- `computeAnomalies`: all branches, including ties, `medianSize` = 0 and fewer than 3 rows
- repeater form validation
- the repeater service places out-of-order `Finished` events by index
- the sidebar filter
- the settings page save flow (with a mocked `TauriService`)
- proxy history (events, restarts, the 5,000 limit, filter), saved proxy config, scope normalization and matching, the proxy service (start/stop/attach/errors/scope), the row context menu, converting a captured request for the repeater, and the Swapper (parts extraction, matching, applying swaps, comparison, persistence, service)

**Proxy tests** (`tools/proxy/*_tests.rs`, `tests/proxy.rs`): body decoding (gzip/br/deflate, cut streams, binary detection, limits), CA creation/reload/permissions and host certificates, hop-by-hop filtering, the loop check, browser lookup and flags, scope normalization and glob matching; integration through real sockets: HTTP exchange, request bodies, compressed responses, unreachable upstream, the CA download page, HTTPS interception verified by a client that trusts only the proxy CA, invalid upstream certificates, scope (out-of-scope requests forwarded but not recorded, live scope changes), and stopping. **Android APK tests** (`tools/android_apk/*_tests.rs`): adb output parsing (devices, packages, `pm path`, version), input validation, tool lookup, and the commands run against fake `adb`/`jadx`/`apktool`/`code` scripts (pull with splits, decompile command lines, partial jadx output, errors); Angular: filtering, saved config, the service flow. **Swapper tests** (`tools/swapper/sender_tests.rs`, `tests/swapper.rs`): validation and header dropping; the exact request reaching a wiremock server, decoded compressed responses, redirects per option, network errors reported. An ignored test runs real headless Chrome through the proxy (`cargo test --test proxy real_chrome -- --ignored`).

---

## 12. Non-functional
- The UI MUST stay responsive with 1,000 results. Enable the table's virtual scroll when there are more than 200 rows.
- No `unwrap()`/`expect()` on user input or I/O paths in Rust.
- Tauri capabilities stay minimal: `core:default` plus nothing else for v1. All HTTP goes through Rust.
- No telemetry and no outbound calls except those the user triggers (for the Proxy, the browser's own requests).
- The Proxy listens on 127.0.0.1 only.

---

## 13. Roadmap (not v1)
HTTP methods other than GET, POST, PUT, PATCH, DELETE, HEAD and OPTIONS; multipart and file bodies; a placeholder in headers; multiple named placeholders; loading values from a file; export to CSV/JSON and copy as cURL; run history; SOCKS and authenticated proxies; a cookie jar option; keyboard shortcuts; Windows/macOS builds and Linux packages (.deb/AppImage).

Candidate future tools: JWT decoder, Base64/URL encoder and decoder, hash generator, response diff, header inspector, cURL ↔ request converter, regex tester, local port scanner.
