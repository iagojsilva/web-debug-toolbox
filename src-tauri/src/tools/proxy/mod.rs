//! Proxy: an intercepting HTTP(S) proxy for the browser; every request and response passing
//! through it is reported to the frontend.

pub mod browser;
pub mod ca;
pub mod capture;
pub mod models;
pub mod scope;
pub mod server;

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use tauri::ipc::Channel;
use tauri::State;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::app_core::http::{client_builder, ClientOptions};
use crate::app_core::settings::{AppSettings, SettingsState};
use crate::error::{error_chain, AppError};
use ca::CertAuthority;
use models::{ProxyConfig, ProxyEvent, ProxyStatus};
use scope::{normalize_scope, SharedScope};
use server::{EventSink, ProxyContext};

/// Longest a single proxied exchange may take (long downloads, server-sent events).
pub const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(3600);
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

type EventSlot = Arc<Mutex<Option<Channel<ProxyEvent>>>>;

struct Running {
    port: u16,
    token: CancellationToken,
    /// Where events go; replaced by `proxy_attach` after the webview reloads.
    channel: EventSlot,
}

#[derive(Default)]
struct Inner {
    running: Option<Running>,
    ca: Option<Arc<CertAuthority>>,
}

pub struct ProxyState {
    /// App config dir: holds the CA files and the browser profile.
    dir: PathBuf,
    inner: Mutex<Inner>,
    /// Shared with the running proxy, so scope changes apply at once.
    scope: SharedScope,
}

impl ProxyState {
    pub fn new(dir: PathBuf) -> Self {
        ProxyState {
            dir,
            inner: Mutex::new(Inner::default()),
            scope: SharedScope::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn ca(&self) -> Result<Arc<CertAuthority>, AppError> {
        let mut inner = self.lock();
        if let Some(ca) = &inner.ca {
            return Ok(Arc::clone(ca));
        }
        let ca = Arc::new(CertAuthority::load_or_create(&self.dir)?);
        inner.ca = Some(Arc::clone(&ca));
        Ok(ca)
    }

    fn set_scope(&self, scope: Vec<String>) {
        *self.scope.write().unwrap_or_else(|e| e.into_inner()) = scope;
    }

    fn status(&self) -> ProxyStatus {
        let inner = self.lock();
        let ca_path = self.dir.join(ca::CA_CERT_FILE);
        ProxyStatus {
            running: inner.running.is_some(),
            port: inner.running.as_ref().map(|r| r.port),
            ca_cert_path: (inner.ca.is_some() || ca_path.exists())
                .then(|| ca_path.display().to_string()),
        }
    }
}

/// Error when the app-wide upstream proxy points at this proxy itself (requests would loop).
pub fn check_no_loop(settings: &AppSettings, port: u16) -> Result<(), AppError> {
    if !settings.proxy.enabled || port == 0 {
        return Ok(());
    }
    let Ok(url) = Url::parse(settings.proxy.url.trim()) else {
        return Ok(());
    };
    let loopback = match url.host() {
        Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => IpAddr::V4(ip).is_loopback(),
        Some(url::Host::Ipv6(ip)) => IpAddr::V6(ip).is_loopback(),
        None => false,
    };
    if loopback && url.port_or_known_default() == Some(port) {
        return Err(AppError::validation(format!(
            "The app-wide proxy in Settings is this proxy (port {port}); requests would loop. \
             Pick another port or turn the app-wide proxy off."
        )));
    }
    Ok(())
}

/// The upstream client: app-wide proxy and TLS options, no redirects (the browser follows them),
/// bodies left compressed (forwarded as received).
pub fn upstream_client(
    config: &ProxyConfig,
    settings: &AppSettings,
) -> Result<reqwest::Client, AppError> {
    client_builder(
        &ClientOptions {
            timeout: UPSTREAM_TIMEOUT,
            follow_redirects: false,
            accept_invalid_certs: config.accept_invalid_certs,
        },
        settings,
    )?
    .no_gzip()
    .no_brotli()
    .no_deflate()
    .connect_timeout(CONNECT_TIMEOUT)
    .build()
    .map_err(|e| AppError::Internal(format!("Could not build HTTP client: {}", error_chain(&e))))
}

#[tauri::command]
pub fn proxy_status(state: State<'_, ProxyState>) -> ProxyStatus {
    state.status()
}

#[tauri::command]
pub async fn proxy_start(
    config: ProxyConfig,
    on_event: Channel<ProxyEvent>,
    state: State<'_, ProxyState>,
    settings: State<'_, SettingsState>,
) -> Result<ProxyStatus, AppError> {
    if state.lock().running.is_some() {
        return Err(AppError::validation("The proxy is already running"));
    }
    let settings = settings.snapshot();
    check_no_loop(&settings, config.port)?;
    let scope = normalize_scope(&config.scope)?;
    let client = upstream_client(&config, &settings)?;
    let ca = state.ca()?;

    let listener = TcpListener::bind(("127.0.0.1", config.port))
        .await
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AddrInUse => {
                AppError::validation(format!("Port {} is already in use", config.port))
            }
            _ => AppError::Io(format!("Could not listen on port {}: {e}", config.port)),
        })?;
    let port = listener.local_addr()?.port();

    let channel: EventSlot = Arc::new(Mutex::new(Some(on_event)));
    let sink: EventSink = {
        let channel = Arc::clone(&channel);
        Arc::new(move |event| {
            let guard = channel.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(ch) = guard.as_ref() {
                if let Err(e) = ch.send(event) {
                    eprintln!("proxy: could not send event to the frontend: {e}");
                }
            }
        })
    };
    let token = CancellationToken::new();
    {
        let mut inner = state.lock();
        if inner.running.is_some() {
            return Err(AppError::validation("The proxy is already running"));
        }
        inner.running = Some(Running {
            port,
            token: token.clone(),
            channel,
        });
    }
    state.set_scope(scope);
    let ctx = Arc::new(ProxyContext::new(
        client,
        ca,
        sink,
        port,
        Arc::clone(&state.scope),
    ));
    tauri::async_runtime::spawn(server::serve(listener, ctx, token));
    Ok(state.status())
}

#[tauri::command]
pub fn proxy_stop(state: State<'_, ProxyState>) -> ProxyStatus {
    if let Some(running) = state.lock().running.take() {
        running.token.cancel();
        // Nothing reaches the frontend after this, even from exchanges still finishing.
        *running.channel.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    state.status()
}

/// Replaces the scope (host patterns whose requests are recorded; empty = all). Applies to the
/// running proxy at once. Returns the normalized list.
#[tauri::command]
pub fn proxy_set_scope(
    scope: Vec<String>,
    state: State<'_, ProxyState>,
) -> Result<Vec<String>, AppError> {
    let scope = normalize_scope(&scope)?;
    state.set_scope(scope.clone());
    Ok(scope)
}

/// Sends the running proxy's events to `on_event` from now on (the webview was reloaded).
#[tauri::command]
pub fn proxy_attach(on_event: Channel<ProxyEvent>, state: State<'_, ProxyState>) -> ProxyStatus {
    if let Some(running) = state.lock().running.as_ref() {
        *running.channel.lock().unwrap_or_else(|e| e.into_inner()) = Some(on_event);
    }
    state.status()
}

/// Opens a Chromium-based browser that uses the proxy and trusts its CA. Returns its name.
#[tauri::command]
pub fn proxy_open_browser(state: State<'_, ProxyState>) -> Result<String, AppError> {
    let port = state
        .lock()
        .running
        .as_ref()
        .map(|r| r.port)
        .ok_or_else(|| AppError::validation("Start the proxy first"))?;
    let ca = state.ca()?;
    let binary = browser::find_browser(std::env::var_os("PATH")).ok_or_else(|| {
        AppError::validation(format!(
            "No Chromium-based browser found (looked for {}). Set your browser's proxy to \
             127.0.0.1:{port} and import the CA certificate instead.",
            browser::CANDIDATES.join(", ")
        ))
    })?;
    let profile = state.dir.join(browser::PROFILE_DIR);
    std::fs::create_dir_all(&profile)?;
    browser::launch(
        &binary,
        &browser::browser_args(port, &ca.spki_sha256_base64(), &profile),
    )
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
