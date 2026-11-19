//! Unit tests for `http.rs`.
//!
//! Project rule: tests live in their own `<file>_tests.rs` file, never inline. See CLAUDE.md.

use super::*;
use crate::app_core::settings::ProxySettings;

fn settings(enabled: bool, url: &str) -> AppSettings {
    AppSettings {
        proxy: ProxySettings {
            enabled,
            url: url.to_string(),
        },
    }
}

#[test]
fn user_agent_has_version() {
    assert_eq!(
        USER_AGENT,
        format!("WebDebugToolbox/{}", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn builds_without_proxy() {
    assert!(build_client(&ClientOptions::default(), &AppSettings::default()).is_ok());
    let opts = ClientOptions {
        timeout: Duration::from_secs(1),
        follow_redirects: false,
        accept_invalid_certs: true,
    };
    assert!(build_client(&opts, &AppSettings::default()).is_ok());
}

#[test]
fn disabled_proxy_with_bad_url_is_ignored() {
    assert!(build_client(&ClientOptions::default(), &settings(false, "garbage")).is_ok());
}

#[test]
fn builds_with_proxy() {
    let s = settings(true, "http://127.0.0.1:8080");
    assert!(build_client(&ClientOptions::default(), &s).is_ok());
}

#[test]
fn invalid_proxy_url_errors() {
    for url in ["not a url", "ftp://127.0.0.1:21", "http://127.0.0.1", ""] {
        let r = build_client(&ClientOptions::default(), &settings(true, url));
        assert!(
            matches!(r, Err(AppError::Validation(_))),
            "expected validation error for {url:?}"
        );
    }
}
