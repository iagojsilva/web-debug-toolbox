//! Unit tests for `settings.rs`.
//!
//! Project rule: tests live in their own `<file>_tests.rs` file, never inline. See CLAUDE.md.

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
