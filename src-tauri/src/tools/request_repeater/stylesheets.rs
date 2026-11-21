//! Fetches the external stylesheets of an HTML response so the sandboxed preview can show them
//! inlined (the preview itself is not allowed to make network requests).
//!
//! `@import` rules are followed and inlined, up to [`MAX_IMPORT_DEPTH`] levels deep.

use futures::future::join_all;
use futures::StreamExt;
use reqwest::header::{HeaderName, HeaderValue};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::error::{error_chain, AppError};
use crate::tools::request_repeater::models::HeaderPair;

/// Most stylesheets fetched for one preview (top-level links).
pub const MAX_STYLESHEETS: usize = 30;
/// Largest stylesheet kept, in bytes. Bigger ones are reported as errors.
pub const MAX_STYLESHEET_BYTES: usize = 2 * 1_048_576;
/// How many levels of `@import` are followed.
pub const MAX_IMPORT_DEPTH: usize = 3;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StylesheetRequest {
    /// Absolute http(s) URLs, in document order.
    pub urls: Vec<String>,
    /// Headers to send with every request (e.g. the original request's Cookie).
    pub headers: Vec<HeaderPair>,
    pub accept_invalid_certs: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FetchedStylesheet {
    pub url: String,
    /// CSS text with `@import`s inlined; `None` when the fetch failed.
    pub css: Option<String>,
    pub error: Option<String>,
}

/// Checks the request: at most [`MAX_STYLESHEETS`] URLs, all absolute http(s).
pub fn validate(req: &StylesheetRequest) -> Result<Vec<Url>, AppError> {
    if req.urls.len() > MAX_STYLESHEETS {
        return Err(AppError::validation(format!(
            "At most {MAX_STYLESHEETS} stylesheets can be loaded"
        )));
    }
    req.urls
        .iter()
        .map(|u| match Url::parse(u) {
            Ok(url) if matches!(url.scheme(), "http" | "https") && url.host().is_some() => Ok(url),
            _ => Err(AppError::validation(format!(
                "Not an absolute http(s) URL: {u}"
            ))),
        })
        .collect()
}

/// Headers with a valid name and value; others are skipped.
fn header_list(headers: &[HeaderPair]) -> Vec<(HeaderName, HeaderValue)> {
    headers
        .iter()
        .filter_map(|h| {
            let name = HeaderName::from_bytes(h.name.trim().as_bytes()).ok()?;
            let value = HeaderValue::from_str(&h.value).ok()?;
            Some((name, value))
        })
        .collect()
}

/// Fetches one URL as text, enforcing [`MAX_STYLESHEET_BYTES`].
async fn fetch_text(
    client: &Client,
    url: &Url,
    headers: &[(HeaderName, HeaderValue)],
) -> Result<String, String> {
    let mut req = client
        .get(url.clone())
        .header("Accept", "text/css,*/*;q=0.1");
    for (name, value) in headers {
        req = req.header(name.clone(), value.clone());
    }
    let resp = req.send().await.map_err(|e| error_chain(&e))?;
    let status = resp.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }
    let mut bytes: Vec<u8> = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| error_chain(&e))?;
        if bytes.len() + chunk.len() > MAX_STYLESHEET_BYTES {
            return Err(format!(
                "Stylesheet is larger than {} MiB",
                MAX_STYLESHEET_BYTES / 1_048_576
            ));
        }
        bytes.extend_from_slice(&chunk);
    }
    let text = String::from_utf8_lossy(&bytes);
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string())
}

/// An `@import` rule found in a stylesheet.
#[derive(Debug, PartialEq)]
pub struct ImportRule {
    /// Byte range of the whole rule, including the trailing `;`.
    pub start: usize,
    pub end: usize,
    pub href: String,
    /// Text after the URL (media query, `layer(...)`, `supports(...)`), trimmed.
    pub condition: String,
}

/// Finds the `@import` rules of a stylesheet, skipping comments and strings.
pub fn find_imports(css: &str) -> Vec<ImportRule> {
    let b = css.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i = css[i + 2..].find("*/").map_or(b.len(), |p| i + 2 + p + 2);
            }
            q @ (b'"' | b'\'') => {
                i = skip_string(b, i, q);
            }
            b'@' if css[i..].len() >= 7 && css[i + 1..i + 7].eq_ignore_ascii_case("import") => {
                match parse_import(css, i) {
                    Some(rule) => {
                        i = rule.end;
                        out.push(rule);
                    }
                    None => i += 7,
                }
            }
            _ => i += 1,
        }
    }
    out
}

/// Index just past the string starting at `start` (quote `q`), honoring backslash escapes.
fn skip_string(b: &[u8], start: usize, q: u8) -> usize {
    let mut i = start + 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            c if c == q => return i + 1,
            b'\n' => return i, // unterminated string ends at the line end (CSS rule)
            _ => i += 1,
        }
    }
    b.len()
}

fn parse_import(css: &str, start: usize) -> Option<ImportRule> {
    let b = css.as_bytes();
    let mut i = start + 7;
    // `@importfoo` is not an import rule.
    if !b.get(i).is_some_and(|c| {
        c.is_ascii_whitespace() || *c == b'"' || *c == b'\'' || *c == b'u' || *c == b'U'
    }) {
        return None;
    }
    while b.get(i).is_some_and(u8::is_ascii_whitespace) {
        i += 1;
    }
    let href;
    if let q @ (b'"' | b'\'') = *b.get(i)? {
        let end = skip_string(b, i, q);
        href = css.get(i + 1..end.checked_sub(1)?)?.to_string();
        i = end;
    } else if css.get(i..i + 4)?.eq_ignore_ascii_case("url(") {
        let close = css[i + 4..].find(')')? + i + 4;
        href = css[i + 4..close]
            .trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .to_string();
        i = close + 1;
    } else {
        return None;
    }
    let semi = css[i..].find(';').map(|p| i + p);
    let (cond_end, end) = match semi {
        Some(p) => (p, p + 1),
        None => (b.len(), b.len()),
    };
    Some(ImportRule {
        start,
        end,
        href,
        condition: css[i..cond_end].trim().to_string(),
    })
}

/// Wraps imported CSS in `@media` when the import had a plain media condition.
fn wrap_condition(css: &str, condition: &str) -> String {
    let lower = condition.to_ascii_lowercase();
    if condition.is_empty() || lower.starts_with("layer") || lower.starts_with("supports") {
        css.to_string()
    } else {
        format!("@media {condition} {{\n{css}\n}}")
    }
}

/// Fetches `url` and inlines its `@import`s recursively. Failed imports become comments.
async fn fetch_with_imports(
    client: &Client,
    url: Url,
    headers: &[(HeaderName, HeaderValue)],
    depth: usize,
) -> Result<String, String> {
    let css = fetch_text(client, &url, headers).await?;
    let imports = find_imports(&css);
    if imports.is_empty() || depth >= MAX_IMPORT_DEPTH {
        return Ok(css);
    }

    let fetched = join_all(imports.iter().map(|rule| {
        let target = url.join(&rule.href);
        async move {
            match target {
                Ok(t) if matches!(t.scheme(), "http" | "https") => {
                    Box::pin(fetch_with_imports(client, t, headers, depth + 1)).await
                }
                Ok(t) => Err(format!("unsupported URL {t}")),
                Err(e) => Err(format!("bad URL {}: {e}", rule.href)),
            }
        }
    }))
    .await;

    let mut out = String::with_capacity(css.len());
    let mut last = 0;
    for (rule, result) in imports.iter().zip(fetched) {
        out.push_str(&css[last..rule.start]);
        match result {
            Ok(inner) => out.push_str(&wrap_condition(&inner, &rule.condition)),
            Err(e) => out.push_str(&format!(
                "/* @import {} failed: {} */",
                rule.href.replace("*/", "* /"),
                e.replace("*/", "* /")
            )),
        }
        last = rule.end;
    }
    out.push_str(&css[last..]);
    Ok(out)
}

/// Fetches every stylesheet concurrently. Never fails as a whole: each entry carries its own error.
pub async fn fetch_stylesheets(
    client: &Client,
    urls: Vec<Url>,
    headers: &[HeaderPair],
) -> Vec<FetchedStylesheet> {
    let headers = header_list(headers);
    let headers = &headers;
    join_all(urls.into_iter().map(|url| async move {
        let key = url.to_string();
        match fetch_with_imports(client, url, headers, 0).await {
            Ok(css) => FetchedStylesheet {
                url: key,
                css: Some(css),
                error: None,
            },
            Err(e) => FetchedStylesheet {
                url: key,
                css: None,
                error: Some(e),
            },
        }
    }))
    .await
}

#[cfg(test)]
#[path = "stylesheets_tests.rs"]
mod tests;
