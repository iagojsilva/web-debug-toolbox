use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepeaterRequest {
    pub url_template: String,
    /// GET when absent.
    #[serde(default)]
    pub method: HttpMethod,
    /// POST/DELETE body; [PLACEHOLDER] is substituted like in the URL. Ignored for GET.
    #[serde(default)]
    pub body_template: Option<String>,
    /// Raw lines; the backend applies trim / skip-empty / encode.
    pub values: Vec<String>,
    pub options: RepeaterOptions,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum HttpMethod {
    #[default]
    Get,
    Post,
    Delete,
}

impl HttpMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
            HttpMethod::Delete => "DELETE",
        }
    }

    /// Whether requests of this method carry the body template (POST and DELETE, not GET).
    pub fn has_body(self) -> bool {
        !matches!(self, HttpMethod::Get)
    }
}

impl From<HttpMethod> for reqwest::Method {
    fn from(m: HttpMethod) -> Self {
        match m {
            HttpMethod::Get => reqwest::Method::GET,
            HttpMethod::Post => reqwest::Method::POST,
            HttpMethod::Delete => reqwest::Method::DELETE,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepeaterOptions {
    pub concurrency: usize, // 1..=50
    pub delay_ms: u64,      // 0..=60000
    pub timeout_secs: u64,  // 1..=300
    pub url_encode: bool,
    pub trim_values: bool,
    pub skip_empty: bool,
    pub follow_redirects: bool,
    pub accept_invalid_certs: bool,
    pub headers: Vec<HeaderPair>,
}

impl Default for RepeaterOptions {
    /// The UI defaults from spec §7.3.
    fn default() -> Self {
        RepeaterOptions {
            concurrency: 5,
            delay_ms: 0,
            timeout_secs: 10,
            url_encode: false,
            trim_values: true,
            skip_empty: true,
            follow_redirects: true,
            accept_invalid_certs: false,
            headers: Vec::new(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct HeaderPair {
    pub name: String,
    pub value: String,
}

// `Finished` carries a whole result; events are sent one at a time and dropped right after, so
// the size difference between variants doesn't matter.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Serialize, Clone)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum RepeaterEvent {
    Started {
        index: usize,
    },
    Finished {
        index: usize,
        result: RepeaterResult,
    },
    Done {
        summary: RunSummary,
    },
}

#[derive(Debug, Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct RepeaterResult {
    /// Processed value before URL-encoding.
    pub value: String,
    /// "GET", "POST" or "DELETE".
    pub method: String,
    /// URL actually requested.
    pub url: String,
    /// Body actually sent (POST/DELETE), after substitution.
    pub request_body: Option<String>,
    /// URL of the response, after redirects.
    pub final_url: Option<String>,
    pub status: Option<u16>,
    /// Dispatch -> body fully read.
    pub duration_ms: u64,
    /// Full body size.
    pub size_bytes: Option<u64>,
    pub content_type: Option<String>,
    /// Including the User-Agent actually sent.
    pub request_headers: Vec<HeaderPair>,
    pub response_headers: Vec<HeaderPair>,
    /// <= 1 MiB, UTF-8 only.
    pub body: Option<String>,
    pub is_binary: bool,
    pub truncated: bool,
    pub error: Option<String>,
    pub cancelled: bool,
}

#[derive(Debug, Serialize, Clone, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RunSummary {
    pub total: usize,
    /// Rows that got an HTTP status (and no error).
    pub ok: usize,
    pub errors: usize,
    pub cancelled: usize,
    pub duration_ms: u64,
}

#[cfg(test)]
#[path = "models_tests.rs"]
mod tests;
