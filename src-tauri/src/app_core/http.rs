//! The single place where `reqwest::Client`s are built. Every HTTP tool MUST use
//! [`build_client`] so that the app-wide proxy and defaults are applied.

use std::time::Duration;

use reqwest::redirect::Policy;
use reqwest::{Client, ClientBuilder, Proxy};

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
    client_builder(opts, settings)?.build().map_err(|e| {
        AppError::Internal(format!("Could not build HTTP client: {}", error_chain(&e)))
    })
}

/// The builder behind [`build_client`], for tools that need extra client settings (the
/// intercepting proxy turns off automatic decompression). Same defaults and app-wide proxy.
pub fn client_builder(
    opts: &ClientOptions,
    settings: &AppSettings,
) -> Result<ClientBuilder, AppError> {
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
    Ok(builder)
}

#[cfg(test)]
#[path = "http_tests.rs"]
mod tests;
