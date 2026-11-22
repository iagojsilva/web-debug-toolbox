//! Core logic of the Request Repeater. No Tauri types here, so everything can
//! be tested directly (see `tests/request_repeater.rs`).

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use reqwest::header::{self, HeaderMap, HeaderName, HeaderValue};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use url::Url;

use super::models::{
    HeaderPair, HttpMethod, RepeaterEvent, RepeaterOptions, RepeaterRequest, RepeaterResult,
    RunSummary,
};
use crate::app_core::http::USER_AGENT as DEFAULT_USER_AGENT;
use crate::error::{error_chain, AppError};

pub const MAX_VALUES: usize = 1000;
pub const BODY_CAP: usize = 1_048_576;
pub const PLACEHOLDER: &str = "[PLACEHOLDER]";
/// Largest accepted body template.
pub const MAX_BODY_TEMPLATE: usize = 1_048_576;
/// Content-Type sent with a request body when no Content-Type header is set (as curl -d does).
pub const FORM_CONTENT_TYPE: &str = "application/x-www-form-urlencoded";

pub const MIN_CONCURRENCY: usize = 1;
pub const MAX_CONCURRENCY: usize = 50;
pub const MAX_DELAY_MS: u64 = 60_000;
pub const MIN_TIMEOUT_SECS: u64 = 1;
pub const MAX_TIMEOUT_SECS: u64 = 300;

/// Error text of rows that were cancelled.
pub const CANCELLED_MESSAGE: &str = "cancelled";

/// Everything except the unreserved characters `A-Z a-z 0-9 - . _ ~`.
const ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// One request ready to be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedRequest {
    /// Index in the processed value list.
    pub index: usize,
    /// Processed value, before URL-encoding.
    pub value: String,
    pub method: HttpMethod,
    /// Final URL to request.
    pub url: String,
    /// Body to send (a method with a body and a non-empty body template), after substitution.
    pub body: Option<String>,
}

type Sink = Arc<dyn Fn(RepeaterEvent) + Send + Sync>;

// ---------------------------------------------------------------------------
// Pure helpers
// ---------------------------------------------------------------------------

/// Strips `\r`, optionally trims, and optionally skips empty lines (after
/// trimming). Entries containing `\n` are split into lines.
pub fn process_values(raw: &[String], opts: &RepeaterOptions) -> Vec<String> {
    raw.iter()
        .flat_map(|chunk| chunk.split('\n'))
        .map(|line| {
            let line = line.replace('\r', "");
            if opts.trim_values {
                line.trim().to_string()
            } else {
                line
            }
        })
        .filter(|v| !(opts.skip_empty && v.is_empty()))
        .collect()
}

/// Percent-encodes every byte of the UTF-8 value that is not unreserved.
pub fn encode_value(value: &str) -> String {
    utf8_percent_encode(value, ENCODE_SET).to_string()
}

/// Replaces every occurrence of [`PLACEHOLDER`] in `template` with `value`.
pub fn substitute(template: &str, value: &str) -> String {
    template.replace(PLACEHOLDER, value)
}

fn validate_options(opts: &RepeaterOptions) -> Result<(), AppError> {
    if !(MIN_CONCURRENCY..=MAX_CONCURRENCY).contains(&opts.concurrency) {
        return Err(AppError::Validation(format!(
            "Concurrency must be between {MIN_CONCURRENCY} and {MAX_CONCURRENCY}"
        )));
    }
    if opts.delay_ms > MAX_DELAY_MS {
        return Err(AppError::Validation(format!(
            "Delay must be between 0 and {MAX_DELAY_MS} ms"
        )));
    }
    if !(MIN_TIMEOUT_SECS..=MAX_TIMEOUT_SECS).contains(&opts.timeout_secs) {
        return Err(AppError::Validation(format!(
            "Timeout must be between {MIN_TIMEOUT_SECS} and {MAX_TIMEOUT_SECS} seconds"
        )));
    }
    Ok(())
}

/// Parses one custom header row. `Ok(None)` means the row is ignored (empty name).
fn parse_header(pair: &HeaderPair) -> Result<Option<(HeaderName, HeaderValue)>, AppError> {
    let name = pair.name.trim();
    if name.is_empty() {
        return Ok(None);
    }
    let header_name = HeaderName::from_bytes(name.as_bytes())
        .map_err(|_| AppError::Validation(format!("Invalid header name: \"{name}\"")))?;
    if pair.value.contains('\r') || pair.value.contains('\n') {
        return Err(AppError::Validation(format!(
            "Value of header \"{name}\" must not contain CR or LF"
        )));
    }
    let header_value = HeaderValue::from_bytes(pair.value.as_bytes())
        .map_err(|_| AppError::Validation(format!("Invalid value for header \"{name}\"")))?;
    Ok(Some((header_name, header_value)))
}

/// The Content-Type set by the custom headers (first one wins), if any.
fn custom_content_type(pairs: &[HeaderPair]) -> Option<&str> {
    pairs
        .iter()
        .find(|p| p.name.trim().eq_ignore_ascii_case("content-type"))
        .map(|p| p.value.as_str())
}

/// Whether a body of this Content-Type is form data (`a=1&b=2`), where values get URL-encoded.
pub fn is_form_content_type(content_type: &str) -> bool {
    content_type
        .split(';')
        .next()
        .is_some_and(|mime| mime.trim().eq_ignore_ascii_case(FORM_CONTENT_TYPE))
}

/// Builds the header map to attach to each request, and the list of headers
/// reported as sent (custom headers plus the User-Agent actually used, and
/// `default_content_type` when given and no Content-Type header is set).
/// Invalid rows are skipped (they are rejected earlier by [`validate`]).
fn build_headers(
    pairs: &[HeaderPair],
    default_content_type: Option<&str>,
) -> (HeaderMap, Vec<HeaderPair>) {
    let mut map = HeaderMap::new();
    let mut sent = Vec::new();
    let mut has_user_agent = false;
    for pair in pairs {
        if let Ok(Some((name, value))) = parse_header(pair) {
            if name == header::USER_AGENT {
                has_user_agent = true;
            }
            map.append(name, value);
            sent.push(HeaderPair {
                name: pair.name.trim().to_string(),
                value: pair.value.clone(),
            });
        }
    }
    if let Some(ct) = default_content_type {
        if !map.contains_key(header::CONTENT_TYPE) {
            if let Ok(value) = HeaderValue::from_str(ct) {
                map.insert(header::CONTENT_TYPE, value);
                sent.push(HeaderPair {
                    name: "Content-Type".to_string(),
                    value: ct.to_string(),
                });
            }
        }
    }
    if !has_user_agent {
        sent.push(HeaderPair {
            name: "User-Agent".to_string(),
            value: DEFAULT_USER_AGENT.to_string(),
        });
    }
    (map, sent)
}

/// Whether the URL template or (for methods with a body) the body contains [`PLACEHOLDER`], i.e. whether the
/// values are used. Without one, a run is a single request sent as-is.
pub fn uses_values(req: &RepeaterRequest) -> bool {
    req.url_template.contains(PLACEHOLDER)
        || (req.method.has_body()
            && req
                .body_template
                .as_deref()
                .is_some_and(|b| b.contains(PLACEHOLDER)))
}

/// Validates the request (spec §7.4) and prepares one request per processed value, or a single
/// request (index 0, empty value) when there is no [`PLACEHOLDER`] (the values are then ignored).
pub fn validate(req: &RepeaterRequest) -> Result<Vec<PreparedRequest>, AppError> {
    let template = req.url_template.trim();
    if template.is_empty() {
        return Err(AppError::validation("URL template is required"));
    }
    let body_template = if req.method.has_body() {
        req.body_template.as_deref().filter(|b| !b.is_empty())
    } else {
        None
    };
    if body_template.is_some_and(|b| b.len() > MAX_BODY_TEMPLATE) {
        return Err(AppError::validation("Request body must be at most 1 MiB"));
    }
    let not_absolute =
        || AppError::validation("URL template must be an absolute http:// or https:// URL");
    let sample = Url::parse(&substitute(template, "x")).map_err(|_| not_absolute())?;
    if !matches!(sample.scheme(), "http" | "https") {
        return Err(not_absolute());
    }
    match sample.host_str() {
        Some(host) if !host.is_empty() => {}
        _ => return Err(not_absolute()),
    }

    validate_options(&req.options)?;
    for pair in &req.options.headers {
        parse_header(pair)?;
    }

    if !uses_values(req) {
        return Ok(vec![PreparedRequest {
            index: 0,
            value: String::new(),
            method: req.method,
            url: template.to_string(),
            body: body_template.map(str::to_string),
        }]);
    }

    let values = process_values(&req.values, &req.options);
    if values.is_empty() {
        return Err(AppError::validation("At least one value is required"));
    }
    if values.len() > MAX_VALUES {
        return Err(AppError::validation("Maximum 1,000 values per run"));
    }

    let url_encode = req.options.url_encode;
    // In a body, values are URL-encoded only for form data; JSON, XML etc. get them as-is.
    let encode_in_body = url_encode
        && body_template.is_some()
        && is_form_content_type(
            custom_content_type(&req.options.headers).unwrap_or(FORM_CONTENT_TYPE),
        );
    Ok(values
        .into_iter()
        .enumerate()
        .map(|(index, value)| {
            let encoded = encode_value(&value);
            let url = substitute(template, if url_encode { &encoded } else { &value });
            let body = body_template
                .map(|b| substitute(b, if encode_in_body { &encoded } else { &value }));
            PreparedRequest {
                index,
                value,
                method: req.method,
                url,
                body,
            }
        })
        .collect())
}

/// Turns the kept body bytes into text. A body cut by the 1 MiB cap in the
/// middle of a UTF-8 sequence is still treated as text (the partial
/// character is dropped).
fn decode_body(kept: Vec<u8>, truncated: bool) -> Option<String> {
    match String::from_utf8(kept) {
        Ok(text) => Some(text),
        Err(e) => {
            let utf8 = e.utf8_error();
            if truncated && utf8.error_len().is_none() {
                let valid = utf8.valid_up_to();
                let mut bytes = e.into_bytes();
                bytes.truncate(valid);
                String::from_utf8(bytes).ok()
            } else {
                None
            }
        }
    }
}

fn describe_error(err: &reqwest::Error, timeout_secs: u64) -> String {
    if err.is_timeout() {
        format!("timeout after {timeout_secs}s")
    } else {
        error_chain(err)
    }
}

fn elapsed_ms(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

fn base_result(req: &PreparedRequest, request_headers: Vec<HeaderPair>) -> RepeaterResult {
    RepeaterResult {
        value: req.value.clone(),
        method: req.method.as_str().to_string(),
        url: req.url.clone(),
        request_body: req.body.clone(),
        request_headers,
        ..RepeaterResult::default()
    }
}

fn cancelled_result(
    req: &PreparedRequest,
    request_headers: Vec<HeaderPair>,
    duration_ms: u64,
) -> RepeaterResult {
    RepeaterResult {
        duration_ms,
        error: Some(CANCELLED_MESSAGE.to_string()),
        cancelled: true,
        ..base_result(req, request_headers)
    }
}

// ---------------------------------------------------------------------------
// Completion tracking
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Ok,
    Error,
    Cancelled,
}

fn classify(result: &RepeaterResult) -> Outcome {
    if result.cancelled {
        Outcome::Cancelled
    } else if result.error.is_some() || result.status.is_none() {
        Outcome::Error
    } else {
        Outcome::Ok
    }
}

/// Records which rows have emitted `Finished`, so each row emits it exactly once.
struct Tracker {
    slots: Mutex<Vec<Option<Outcome>>>,
}

impl Tracker {
    fn new(len: usize) -> Self {
        Tracker {
            slots: Mutex::new(vec![None; len]),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Option<Outcome>>> {
        self.slots.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Marks the row finished; returns false if it already was.
    fn claim(&self, pos: usize, outcome: Outcome) -> bool {
        let mut slots = self.lock();
        match slots.get_mut(pos) {
            Some(slot) if slot.is_none() => {
                *slot = Some(outcome);
                true
            }
            _ => false,
        }
    }

    fn is_finished(&self, pos: usize) -> bool {
        self.lock().get(pos).map_or(true, Option::is_some)
    }

    fn summary(&self, duration_ms: u64) -> RunSummary {
        let slots = self.lock();
        let mut summary = RunSummary {
            total: slots.len(),
            duration_ms,
            ..RunSummary::default()
        };
        for slot in slots.iter() {
            match slot {
                Some(Outcome::Ok) => summary.ok += 1,
                Some(Outcome::Cancelled) => summary.cancelled += 1,
                Some(Outcome::Error) | None => summary.errors += 1,
            }
        }
        summary
    }
}

fn finish(tracker: &Tracker, sink: &Sink, pos: usize, index: usize, result: RepeaterResult) {
    if tracker.claim(pos, classify(&result)) {
        sink(RepeaterEvent::Finished { index, result });
    }
}

// ---------------------------------------------------------------------------
// Execution
// ---------------------------------------------------------------------------

/// Sends one request and reads the response body (keeping at most [`BODY_CAP`] bytes).
async fn execute(
    client: &reqwest::Client,
    req: &PreparedRequest,
    headers: &HeaderMap,
    sent_headers: &[HeaderPair],
    timeout_secs: u64,
    dispatched_at: Instant,
) -> RepeaterResult {
    let mut result = base_result(req, sent_headers.to_vec());

    let mut builder = client
        .request(req.method.into(), req.url.as_str())
        .headers(headers.clone());
    if let Some(body) = &req.body {
        builder = builder.body(body.clone());
    }
    let mut response = match builder.send().await {
        Ok(response) => response,
        Err(e) => {
            result.error = Some(describe_error(&e, timeout_secs));
            result.duration_ms = elapsed_ms(dispatched_at);
            return result;
        }
    };

    result.status = Some(response.status().as_u16());
    result.final_url = Some(response.url().to_string());
    result.response_headers = response
        .headers()
        .iter()
        .map(|(name, value)| HeaderPair {
            name: name.as_str().to_string(),
            value: String::from_utf8_lossy(value.as_bytes()).into_owned(),
        })
        .collect();
    result.content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned());

    let mut kept: Vec<u8> = Vec::new();
    let mut total: u64 = 0;
    let mut truncated = false;
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) => {
                total = total.saturating_add(chunk.len() as u64);
                let room = BODY_CAP.saturating_sub(kept.len());
                if chunk.len() > room {
                    kept.extend_from_slice(&chunk[..room]);
                    truncated = true;
                } else {
                    kept.extend_from_slice(&chunk);
                }
            }
            Ok(None) => break,
            Err(e) => {
                result.error = Some(describe_error(&e, timeout_secs));
                break;
            }
        }
    }

    result.size_bytes = Some(total);
    result.truncated = truncated;
    result.body = decode_body(kept, truncated);
    result.is_binary = result.body.is_none();
    result.duration_ms = elapsed_ms(dispatched_at);
    result
}

/// Runs the prepared requests and reports progress through `sink`.
///
/// - Requests are dispatched in order. Each dispatch waits until `delay_ms`
///   has passed since the previous dispatch started, and takes a semaphore
///   permit so at most `concurrency` requests are in flight.
/// - `Started` is sent on dispatch, `Finished` on completion, `Done` at the end.
/// - On cancel, every row that has not finished (in flight or never
///   dispatched) gets a `Finished` with `cancelled = true`.
///
/// Must be called inside a Tokio runtime. Never panics on bad input.
pub async fn run<S>(
    client: reqwest::Client,
    prepared: Vec<PreparedRequest>,
    opts: &RepeaterOptions,
    cancel: CancellationToken,
    sink: S,
) -> RunSummary
where
    S: Fn(RepeaterEvent) + Send + Sync + 'static,
{
    let run_started = Instant::now();
    let sink: Sink = Arc::new(sink);

    let concurrency = opts.concurrency.clamp(MIN_CONCURRENCY, MAX_CONCURRENCY);
    let delay = Duration::from_millis(opts.delay_ms.min(MAX_DELAY_MS));
    let timeout_secs = opts.timeout_secs;
    let has_body = prepared.iter().any(|p| p.body.is_some());
    let (header_map, sent_headers) =
        build_headers(&opts.headers, has_body.then_some(FORM_CONTENT_TYPE));
    let header_map = Arc::new(header_map);
    let sent_headers = Arc::new(sent_headers);

    let tracker = Arc::new(Tracker::new(prepared.len()));
    let semaphore = Arc::new(Semaphore::new(concurrency));
    let mut tasks: JoinSet<()> = JoinSet::new();
    let mut last_dispatch: Option<Instant> = None;

    for (pos, req) in prepared.iter().enumerate() {
        if cancel.is_cancelled() {
            break;
        }

        // Minimum gap between the starts of consecutive requests.
        if let Some(last) = last_dispatch {
            let deadline = last + delay;
            if deadline > Instant::now() {
                let cancelled = tokio::select! {
                    biased;
                    _ = cancel.cancelled() => true,
                    _ = tokio::time::sleep_until(deadline) => false,
                };
                if cancelled {
                    break;
                }
            }
        }

        // Concurrency limit.
        let permit = tokio::select! {
            biased;
            _ = cancel.cancelled() => None,
            permit = Arc::clone(&semaphore).acquire_owned() => permit.ok(),
        };
        let Some(permit) = permit else {
            break;
        };

        let dispatched_at = Instant::now();
        last_dispatch = Some(dispatched_at);
        sink(RepeaterEvent::Started { index: req.index });

        let req = req.clone();
        let client = client.clone();
        let task_cancel = cancel.clone();
        let header_map = Arc::clone(&header_map);
        let sent_headers = Arc::clone(&sent_headers);
        let tracker = Arc::clone(&tracker);
        let sink = Arc::clone(&sink);

        tasks.spawn(async move {
            let _permit = permit;
            let outcome = tokio::select! {
                _ = task_cancel.cancelled() => None,
                result = execute(
                    &client,
                    &req,
                    &header_map,
                    &sent_headers,
                    timeout_secs,
                    dispatched_at,
                ) => Some(result),
            };
            let result = match outcome {
                Some(result) => result,
                None => cancelled_result(&req, sent_headers.to_vec(), elapsed_ms(dispatched_at)),
            };
            finish(&tracker, &sink, pos, req.index, result);
        });
    }

    while let Some(joined) = tasks.join_next().await {
        if let Err(e) = joined {
            eprintln!("request repeater: a request task failed: {e}");
        }
    }

    // Rows that never finished: never dispatched (cancelled), or a task that
    // failed unexpectedly.
    let was_cancelled = cancel.is_cancelled();
    for (pos, req) in prepared.iter().enumerate() {
        if tracker.is_finished(pos) {
            continue;
        }
        let result = if was_cancelled {
            cancelled_result(req, Vec::new(), 0)
        } else {
            RepeaterResult {
                error: Some("internal error: the request did not complete".to_string()),
                ..base_result(req, Vec::new())
            }
        };
        finish(&tracker, &sink, pos, req.index, result);
    }

    let summary = tracker.summary(elapsed_ms(run_started));
    sink(RepeaterEvent::Done {
        summary: summary.clone(),
    });
    summary
}

#[cfg(test)]
#[path = "runner_tests.rs"]
mod tests;
