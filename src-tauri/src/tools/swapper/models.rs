use serde::{Deserialize, Serialize};

pub use crate::tools::proxy::models::{CapturedResponse, HeaderPair};

/// One fully specified request (the swapped one or the unchanged base).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwapperRequest {
    /// Any HTTP method token (sent as is).
    pub method: String,
    pub url: String,
    /// Sent in order; connection-level headers, `Content-Length` and `Accept-Encoding` are
    /// dropped, and `Host` too when it repeats the URL's host.
    pub headers: Vec<HeaderPair>,
    pub body: Option<String>,
    #[serde(default)]
    pub follow_redirects: bool,
    #[serde(default)]
    pub accept_invalid_certs: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SwapperResult {
    /// Null when the request failed before a response arrived.
    pub response: Option<CapturedResponse>,
    /// URL of the response (differs from the request URL after redirects).
    pub final_url: Option<String>,
    pub error: Option<String>,
    /// Headers actually sent (after dropping, plus the default User-Agent when none was given).
    pub sent_headers: Vec<HeaderPair>,
    pub duration_ms: u64,
}
