use serde::{Deserialize, Serialize};

/// Default listening port (8080 is left free for Burp/ZAP, the app-wide upstream proxy default).
pub const DEFAULT_PORT: u16 = 8888;

/// Settings the proxy is started with.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ProxyConfig {
    /// Port on 127.0.0.1. 0 picks a free port (used by tests).
    pub port: u16,
    /// Accept invalid/self-signed certificates from upstream servers.
    pub accept_invalid_certs: bool,
    /// Host patterns whose requests are recorded; empty records everything.
    pub scope: Vec<String>,
}

impl Default for ProxyConfig {
    fn default() -> Self {
        ProxyConfig {
            port: DEFAULT_PORT,
            accept_invalid_certs: false,
            scope: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProxyStatus {
    pub running: bool,
    /// Port actually bound while running.
    pub port: Option<u16>,
    /// PEM file of the CA certificate that signs the intercepted HTTPS sites.
    pub ca_cert_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HeaderPair {
    pub name: String,
    pub value: String,
}

/// A captured request or response body, prepared for display.
#[derive(Debug, Clone, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct CapturedBody {
    /// Size on the wire (still compressed), in bytes.
    pub size_bytes: u64,
    /// Decoded text (after Content-Encoding), at most [`crate::tools::proxy::capture::MAX_DISPLAY`]
    /// bytes; null when empty, binary or undecodable.
    pub text: Option<String>,
    pub is_binary: bool,
    /// The text is cut (body larger than the capture or display limit).
    pub truncated: bool,
    /// Content-Encoding that was decoded for display (gzip, br, deflate), if any.
    pub decoded_from: Option<String>,
    /// Why the body could not be decoded for display, if it could not.
    pub decode_error: Option<String>,
}

/// A request received from the browser.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CapturedRequest {
    /// Increasing per proxy start, from 1.
    pub id: u64,
    /// Unix time in milliseconds.
    pub started_at: u64,
    pub method: String,
    /// Absolute URL (https:// for intercepted TLS).
    pub url: String,
    pub headers: Vec<HeaderPair>,
    pub body: CapturedBody,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CapturedResponse {
    pub status: u16,
    pub headers: Vec<HeaderPair>,
    pub body: CapturedBody,
    /// Request received -> response body fully forwarded.
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[allow(clippy::large_enum_variant)]
pub enum ProxyEvent {
    /// The browser sent a request (emitted before it is forwarded).
    Request { request: CapturedRequest },
    /// The response was fully forwarded to the browser.
    Response { id: u64, response: CapturedResponse },
    /// The request could not be completed (upstream unreachable, TLS error, browser gone…).
    /// `response` is set when the error happened while streaming the response body.
    Failed {
        id: u64,
        error: String,
        duration_ms: u64,
        response: Option<CapturedResponse>,
    },
}
