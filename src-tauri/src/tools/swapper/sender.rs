//! Sends one Swapper request and records its response. No Tauri types (tested directly).

use std::time::{Duration, Instant};

use futures::StreamExt;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, CONTENT_TYPE, USER_AGENT};
use url::Url;

use super::models::{HeaderPair, SwapperRequest, SwapperResult};
use crate::app_core::http::USER_AGENT as DEFAULT_USER_AGENT;
use crate::error::{error_chain, AppError};
use crate::tools::proxy::capture::BodyRecorder;
use crate::tools::proxy::models::CapturedResponse;

pub const TIMEOUT: Duration = Duration::from_secs(30);
/// Largest request body accepted (the proxy records up to 4 MiB).
pub const MAX_BODY: usize = 4 * 1024 * 1024;

/// Headers never sent as given: the client manages them.
const DROPPED: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-connection",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
    "content-length",
    // Left to the client so it can decompress the response for display.
    "accept-encoding",
];

/// A validated request, ready to send.
#[derive(Debug)]
pub struct Prepared {
    pub method: reqwest::Method,
    pub url: Url,
    pub headers: HeaderMap,
    pub body: Option<String>,
}

pub fn validate(req: &SwapperRequest) -> Result<Prepared, AppError> {
    let method = reqwest::Method::from_bytes(req.method.trim().as_bytes())
        .map_err(|_| AppError::validation(format!("Invalid HTTP method {:?}", req.method)))?;
    let url = Url::parse(req.url.trim())
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some())
        .ok_or_else(|| AppError::validation("URL must be an absolute http:// or https:// URL"))?;
    if req.body.as_ref().is_some_and(|b| b.len() > MAX_BODY) {
        return Err(AppError::validation("Request body must be at most 4 MiB"));
    }
    let authority = authority(&url);
    let mut headers = HeaderMap::new();
    for h in &req.headers {
        let lower = h.name.trim().to_ascii_lowercase();
        if DROPPED.contains(&lower.as_str()) {
            continue;
        }
        if lower == "host" && h.value.trim().eq_ignore_ascii_case(&authority) {
            continue;
        }
        let name = HeaderName::from_bytes(lower.as_bytes())
            .map_err(|_| AppError::validation(format!("Invalid header name {:?}", h.name)))?;
        let value = HeaderValue::from_str(&h.value)
            .map_err(|_| AppError::validation(format!("Invalid value for header {:?}", h.name)))?;
        headers.append(name, value);
    }
    if !headers.contains_key(USER_AGENT) {
        headers.insert(USER_AGENT, HeaderValue::from_static(DEFAULT_USER_AGENT));
    }
    Ok(Prepared {
        method,
        url,
        headers,
        body: req.body.clone(),
    })
}

/// `host[:port]` with the default port left out, like a browser's Host header.
fn authority(url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    match url.port() {
        Some(p) => format!("{host}:{p}"),
        None => host.to_string(),
    }
}

pub fn header_pairs(headers: &HeaderMap) -> Vec<HeaderPair> {
    headers
        .iter()
        .map(|(n, v)| HeaderPair {
            name: n.as_str().to_string(),
            value: String::from_utf8_lossy(v.as_bytes()).into_owned(),
        })
        .collect()
}

/// Sends the request with `client` (built with automatic decompression) and records the response.
/// Network errors become `error`, never an `Err`.
pub async fn send(client: &reqwest::Client, prepared: Prepared) -> SwapperResult {
    let sent_headers = header_pairs(&prepared.headers);
    let started = Instant::now();
    let mut builder = client
        .request(prepared.method, prepared.url.clone())
        .headers(prepared.headers);
    if let Some(body) = prepared.body {
        builder = builder.body(body);
    }
    let elapsed = |s: Instant| s.elapsed().as_millis() as u64;
    let resp = match builder.send().await {
        Ok(r) => r,
        Err(e) => {
            return SwapperResult {
                response: None,
                final_url: None,
                error: Some(error_chain(&e)),
                sent_headers,
                duration_ms: elapsed(started),
            }
        }
    };
    let status = resp.status().as_u16();
    let headers = resp.headers().clone();
    let final_url = resp.url().to_string();
    let mut recorder = BodyRecorder::default();
    let mut stream = resp.bytes_stream();
    let mut error = None;
    while let Some(chunk) = stream.next().await {
        match chunk {
            Ok(bytes) => recorder.push(&bytes),
            Err(e) => {
                error = Some(format!("the response body failed: {}", error_chain(&e)));
                break;
            }
        }
    }
    let text = |name| {
        headers
            .get(name)
            .and_then(|v: &HeaderValue| v.to_str().ok())
    };
    let body = recorder.finish(text(reqwest::header::CONTENT_ENCODING), text(CONTENT_TYPE));
    let duration_ms = elapsed(started);
    SwapperResult {
        response: Some(CapturedResponse {
            status,
            headers: header_pairs(&headers),
            body,
            duration_ms,
        }),
        final_url: Some(final_url),
        error,
        sent_headers,
        duration_ms,
    }
}

#[cfg(test)]
#[path = "sender_tests.rs"]
mod tests;
