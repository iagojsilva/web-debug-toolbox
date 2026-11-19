use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};
use tauri::State;
use url::Url;

use crate::error::AppError;

/// File name of the settings file inside the app config dir.
pub const SETTINGS_FILE: &str = "settings.json";

/// Default proxy URL (Burp Suite / ZAP default listener).
pub const DEFAULT_PROXY_URL: &str = "http://127.0.0.1:8080";

#[derive(Debug, Serialize, Deserialize, Clone, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub proxy: ProxySettings,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ProxySettings {
    pub enabled: bool,
    pub url: String,
}

impl Default for ProxySettings {
    fn default() -> Self {
        ProxySettings {
            enabled: false,
            url: DEFAULT_PROXY_URL.to_string(),
        }
    }
}

/// App-wide settings, loaded once at startup and registered with `.manage()`.
pub struct SettingsState {
    pub settings: RwLock<AppSettings>,
    pub path: PathBuf,
}

impl SettingsState {
    pub fn new(settings: AppSettings, path: PathBuf) -> Self {
        SettingsState {
            settings: RwLock::new(settings),
            path,
        }
    }

    /// Returns a copy of the current settings.
    pub fn snapshot(&self) -> AppSettings {
        self.settings
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn replace(&self, settings: AppSettings) {
        let mut guard = self.settings.write().unwrap_or_else(|e| e.into_inner());
        *guard = settings;
    }
}

/// Loads the settings from `path`. A missing file gives the defaults; an
/// unreadable or invalid file gives the defaults and logs a warning.
pub fn load_from(path: &Path) -> AppSettings {
    match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<AppSettings>(&text) {
            Ok(settings) => settings,
            Err(e) => {
                eprintln!(
                    "warning: invalid settings file {} ({e}); using defaults",
                    path.display()
                );
                AppSettings::default()
            }
        },
        Err(e) if e.kind() == ErrorKind::NotFound => AppSettings::default(),
        Err(e) => {
            eprintln!(
                "warning: could not read settings file {} ({e}); using defaults",
                path.display()
            );
            AppSettings::default()
        }
    }
}

/// Saves the settings to `path` as pretty JSON, creating parent dirs.
pub fn save_to(path: &Path, settings: &AppSettings) -> Result<(), AppError> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| AppError::Io(format!("Could not create {}: {e}", parent.display())))?;
        }
    }
    let json = serde_json::to_string_pretty(settings)?;
    fs::write(path, json)
        .map_err(|e| AppError::Io(format!("Could not write {}: {e}", path.display())))?;
    Ok(())
}

/// Validates the settings (§5.4). When the proxy is enabled its URL must be
/// an http/https URL with a host and an explicit port.
pub fn validate(settings: &AppSettings) -> Result<(), AppError> {
    if !settings.proxy.enabled {
        return Ok(());
    }
    let raw = settings.proxy.url.trim();
    if raw.is_empty() {
        return Err(AppError::validation("Proxy URL is required"));
    }
    let url =
        Url::parse(raw).map_err(|e| AppError::Validation(format!("Invalid proxy URL: {e}")))?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(AppError::validation(
            "Proxy URL must use the http or https scheme",
        ));
    }
    match url.host_str() {
        Some(h) if !h.is_empty() => {}
        _ => return Err(AppError::validation("Proxy URL must include a host")),
    }
    if url.port().is_none() && !has_explicit_port(raw) {
        return Err(AppError::validation(
            "Proxy URL must include a port (e.g. http://127.0.0.1:8080)",
        ));
    }
    Ok(())
}

/// `Url::port()` hides ports equal to the scheme default (e.g. `:80` for
/// http), so check the raw authority for an explicit `:<digits>`.
fn has_explicit_port(raw: &str) -> bool {
    let after_scheme = match raw.find("://") {
        Some(i) => &raw[i + 3..],
        None => return false,
    };
    let authority = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let port_part = if let Some(rest) = host_port.strip_prefix('[') {
        match rest.find(']') {
            Some(i) => &rest[i + 1..],
            None => return false,
        }
    } else {
        match host_port.rfind(':') {
            Some(i) => &host_port[i..],
            None => return false,
        }
    };
    match port_part.strip_prefix(':') {
        Some(p) => !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()),
        None => false,
    }
}

#[tauri::command]
pub fn settings_get(state: State<'_, SettingsState>) -> Result<AppSettings, AppError> {
    Ok(state.snapshot())
}

#[tauri::command]
pub fn settings_set(
    settings: AppSettings,
    state: State<'_, SettingsState>,
) -> Result<AppSettings, AppError> {
    let mut settings = settings;
    settings.proxy.url = settings.proxy.url.trim().to_string();
    validate(&settings)?;
    save_to(&state.path, &settings)?;
    state.replace(settings.clone());
    Ok(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_proxy(enabled: bool, url: &str) -> AppSettings {
        AppSettings {
            proxy: ProxySettings {
                enabled,
                url: url.to_string(),
            },
        }
    }

    fn is_validation(r: Result<(), AppError>) -> bool {
        matches!(r, Err(AppError::Validation(_)))
    }

    #[test]
    fn defaults() {
        let s = AppSettings::default();
        assert!(!s.proxy.enabled);
        assert_eq!(s.proxy.url, "http://127.0.0.1:8080");
    }

    #[test]
    fn serializes_camel_case() {
        let json = serde_json::to_value(AppSettings::default()).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "proxy": { "enabled": false, "url": "http://127.0.0.1:8080" } })
        );
    }

    #[test]
    fn missing_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let s = load_from(&dir.path().join("nope").join(SETTINGS_FILE));
        assert_eq!(s, AppSettings::default());
    }

    #[test]
    fn invalid_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SETTINGS_FILE);
        fs::write(&path, "{ this is not json").unwrap();
        assert_eq!(load_from(&path), AppSettings::default());
        fs::write(&path, r#"{"proxy": {"enabled": "yes"}}"#).unwrap();
        assert_eq!(load_from(&path), AppSettings::default());
    }

    #[test]
    fn partial_file_fills_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SETTINGS_FILE);
        fs::write(&path, r#"{"proxy": {"enabled": true}}"#).unwrap();
        let s = load_from(&path);
        assert!(s.proxy.enabled);
        assert_eq!(s.proxy.url, DEFAULT_PROXY_URL);
        fs::write(&path, "{}").unwrap();
        assert_eq!(load_from(&path), AppSettings::default());
    }

    #[test]
    fn save_then_load_round_trips_and_creates_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a").join("b").join(SETTINGS_FILE);
        let s = with_proxy(true, "http://10.0.0.1:9090");
        save_to(&path, &s).unwrap();
        assert_eq!(load_from(&path), s);
        // pretty JSON
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains('\n'));
    }

    #[test]
    fn disabled_proxy_is_always_valid() {
        assert!(validate(&with_proxy(false, "garbage")).is_ok());
        assert!(validate(&with_proxy(false, "")).is_ok());
    }

    #[test]
    fn enabled_proxy_valid_urls() {
        assert!(validate(&with_proxy(true, "http://127.0.0.1:8080")).is_ok());
        assert!(validate(&with_proxy(true, "https://proxy.local:3128")).is_ok());
        assert!(validate(&with_proxy(true, "http://127.0.0.1:80")).is_ok());
        assert!(validate(&with_proxy(true, "http://[::1]:8080")).is_ok());
        assert!(validate(&with_proxy(true, "  http://127.0.0.1:8080/  ")).is_ok());
    }

    #[test]
    fn enabled_proxy_invalid_urls() {
        assert!(is_validation(validate(&with_proxy(true, ""))));
        assert!(is_validation(validate(&with_proxy(true, "not a url"))));
        assert!(is_validation(validate(&with_proxy(true, "127.0.0.1:8080"))));
        assert!(is_validation(validate(&with_proxy(
            true,
            "socks5://127.0.0.1:1080"
        ))));
        assert!(is_validation(validate(&with_proxy(
            true,
            "ftp://127.0.0.1:21"
        ))));
        assert!(is_validation(validate(&with_proxy(
            true,
            "http://127.0.0.1"
        ))));
        assert!(is_validation(validate(&with_proxy(true, "http://[::1]"))));
        assert!(is_validation(validate(&with_proxy(true, "http://:8080"))));
    }

    #[test]
    fn explicit_port_detection() {
        assert!(has_explicit_port("http://h:80"));
        assert!(has_explicit_port("http://u:p@h:80/x"));
        assert!(has_explicit_port("http://[::1]:80"));
        assert!(!has_explicit_port("http://h"));
        assert!(!has_explicit_port("http://u:p@h/x"));
        assert!(!has_explicit_port("http://[::1]"));
        assert!(!has_explicit_port("http://h:"));
    }
}
