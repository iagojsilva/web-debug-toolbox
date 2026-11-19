//! The single place where `reqwest::Client`s are built. Every HTTP tool MUST use
//! [`build_client`] so that the app-wide proxy and defaults are applied.

use std::time::Duration;

use reqwest::redirect::Policy;
use reqwest::{Client, Proxy};

use crate::app_core::settings::{validate as validate_settings, AppSettings};
use crate::error::{error_chain, AppError};

/// Default User-Agent sent by every HTTP tool.
pub const USER_AGENT: &str = concat!("WebDebugToolbox/", env!("CARGO_PKG_VERSION"));

/// Maximum number of redirects followed when `follow_redirects` is on.
pub const MAX_REDIRECTS: usize = 10;

#[derive(Debug, Clone)]
pub struct ClientOptions {
    pub timeout: Duration,
    pub follow_redirects: bool,
    pub accept_invalid_certs: bool,
}

impl Default for ClientOptions {
    fn default() -> Self {
        ClientOptions {
            timeout: Duration::from_secs(10),
            follow_redirects: true,
            accept_invalid_certs: false,
        }
    }
}

/// Builds a client applying the timeout, redirect policy, TLS leniency, the
/// app-wide proxy and the default User-Agent. No cookie store is used.
pub fn build_client(opts: &ClientOptions, settings: &AppSettings) -> Result<Client, AppError> {
    let redirect = if opts.follow_redirects {
        Policy::limited(MAX_REDIRECTS)
    } else {
        Policy::none()
    };

    let mut builder = Client::builder()
        .timeout(opts.timeout)
        .redirect(redirect)
        .danger_accept_invalid_certs(opts.accept_invalid_certs || settings.proxy.enabled)
        .user_agent(USER_AGENT);

    if settings.proxy.enabled {
        validate_settings(settings)?;
        let proxy = Proxy::all(settings.proxy.url.trim())
            .map_err(|e| AppError::Validation(format!("Invalid proxy URL: {}", error_chain(&e))))?;
        builder = builder.proxy(proxy);
    } else {
        // Ignore HTTP(S)_PROXY env vars: only the app setting decides.
        builder = builder.no_proxy();
    }

    builder.build().map_err(|e| {
        AppError::Internal(format!("Could not build HTTP client: {}", error_chain(&e)))
    })
}

#[cfg(test)]
mod tests {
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
}
