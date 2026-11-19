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
    HeaderPair, RepeaterEvent, RepeaterOptions, RepeaterRequest, RepeaterResult, RunSummary,
};
use crate::app_core::http::USER_AGENT as DEFAULT_USER_AGENT;
use crate::error::{error_chain, AppError};

pub const MAX_VALUES: usize = 1000;
pub const BODY_CAP: usize = 1_048_576;
pub const PLACEHOLDER: &str = "[PLACEHOLDER]";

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
    /// Final URL to request.
    pub url: String,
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

/// Builds the header map to attach to each request, and the list of headers
/// reported as sent (custom headers plus the User-Agent actually used).
/// Invalid rows are skipped (they are rejected earlier by [`validate`]).
fn build_headers(pairs: &[HeaderPair]) -> (HeaderMap, Vec<HeaderPair>) {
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
    if !has_user_agent {
        sent.push(HeaderPair {
            name: "User-Agent".to_string(),
            value: DEFAULT_USER_AGENT.to_string(),
        });
    }
    (map, sent)
}

/// Validates the request (spec §7.4) and prepares one request per processed value.
pub fn validate(req: &RepeaterRequest) -> Result<Vec<PreparedRequest>, AppError> {
    let template = req.url_template.trim();
    if template.is_empty() {
        return Err(AppError::validation("URL template is required"));
    }
    if !template.contains(PLACEHOLDER) {
        return Err(AppError::Validation(format!(
            "URL template must contain {PLACEHOLDER}"
        )));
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

    let values = process_values(&req.values, &req.options);
    if values.is_empty() {
        return Err(AppError::validation("At least one value is required"));
    }
    if values.len() > MAX_VALUES {
        return Err(AppError::validation("Maximum 1,000 values per run"));
    }

    let url_encode = req.options.url_encode;
    Ok(values
        .into_iter()
        .enumerate()
        .map(|(index, value)| {
            let url = if url_encode {
                substitute(template, &encode_value(&value))
            } else {
                substitute(template, &value)
            };
            PreparedRequest { index, value, url }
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
        url: req.url.clone(),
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

/// Sends one GET and reads the body (keeping at most [`BODY_CAP`] bytes).
async fn execute(
    client: &reqwest::Client,
    req: &PreparedRequest,
    headers: &HeaderMap,
    sent_headers: &[HeaderPair],
    timeout_secs: u64,
    dispatched_at: Instant,
) -> RepeaterResult {
    let mut result = base_result(req, sent_headers.to_vec());

    let mut response = match client
        .get(req.url.as_str())
        .headers(headers.clone())
        .send()
        .await
    {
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
    let (header_map, sent_headers) = build_headers(&opts.headers);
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

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn request(template: &str, values: &[&str]) -> RepeaterRequest {
        RepeaterRequest {
            url_template: template.to_string(),
            values: strings(values),
            options: RepeaterOptions::default(),
        }
    }

    fn validation_message(r: Result<Vec<PreparedRequest>, AppError>) -> String {
        match r {
            Err(AppError::Validation(m)) => m,
            other => panic!("expected a validation error, got {other:?}"),
        }
    }

    // --- substitution ---

    #[test]
    fn substitutes_single_placeholder() {
        assert_eq!(substitute("http://h/[PLACEHOLDER]", "abc"), "http://h/abc");
    }

    #[test]
    fn substitutes_every_occurrence() {
        assert_eq!(
            substitute(
                "http://h/[PLACEHOLDER]?q=[PLACEHOLDER]&r=[PLACEHOLDER]",
                "v"
            ),
            "http://h/v?q=v&r=v"
        );
    }

    #[test]
    fn placeholder_is_case_sensitive() {
        assert_eq!(
            substitute("http://h/[placeholder]", "v"),
            "http://h/[placeholder]"
        );
    }

    // --- encoding ---

    #[test]
    fn encodes_special_characters() {
        assert_eq!(encode_value("a b/c"), "a%20b%2Fc");
        assert_eq!(encode_value("?&=#%+"), "%3F%26%3D%23%25%2B");
        assert_eq!(encode_value("[x]"), "%5Bx%5D");
    }

    #[test]
    fn keeps_unreserved_characters() {
        let unreserved = "ABCxyz019-._~";
        assert_eq!(encode_value(unreserved), unreserved);
    }

    #[test]
    fn encodes_utf8_bytes() {
        assert_eq!(encode_value("ç"), "%C3%A7");
        assert_eq!(encode_value("日"), "%E6%97%A5");
    }

    // --- processing ---

    #[test]
    fn trims_and_skips_empty() {
        let opts = RepeaterOptions::default();
        let raw = strings(&["  a  ", "", "   ", "b\r", "\tc"]);
        assert_eq!(process_values(&raw, &opts), strings(&["a", "b", "c"]));
    }

    #[test]
    fn no_trim_keeps_whitespace_but_strips_cr() {
        let opts = RepeaterOptions {
            trim_values: false,
            ..RepeaterOptions::default()
        };
        let raw = strings(&[" a ", "", "b\r", "  "]);
        assert_eq!(process_values(&raw, &opts), strings(&[" a ", "b", "  "]));
    }

    #[test]
    fn no_skip_keeps_empty_lines() {
        let opts = RepeaterOptions {
            skip_empty: false,
            ..RepeaterOptions::default()
        };
        let raw = strings(&["a", "", "  ", "\r"]);
        assert_eq!(process_values(&raw, &opts), strings(&["a", "", "", ""]));
    }

    #[test]
    fn splits_embedded_newlines() {
        let opts = RepeaterOptions::default();
        let raw = strings(&["a\r\nb\n\nc"]);
        assert_eq!(process_values(&raw, &opts), strings(&["a", "b", "c"]));
    }

    #[test]
    fn duplicates_are_kept() {
        let opts = RepeaterOptions::default();
        let raw = strings(&["a", "a"]);
        assert_eq!(process_values(&raw, &opts), strings(&["a", "a"]));
    }

    // --- validation: success ---

    #[test]
    fn prepares_encoded_urls_with_indexes() {
        let prepared = validate(&request("http://h/[PLACEHOLDER]", &["a b/c", "", " d "])).unwrap();
        assert_eq!(
            prepared,
            vec![
                PreparedRequest {
                    index: 0,
                    value: "a b/c".into(),
                    url: "http://h/a%20b%2Fc".into()
                },
                PreparedRequest {
                    index: 1,
                    value: "d".into(),
                    url: "http://h/d".into()
                },
            ]
        );
    }

    #[test]
    fn prepares_unencoded_urls() {
        let mut req = request("https://h/?q=[PLACEHOLDER]", &["a/b"]);
        req.options.url_encode = false;
        let prepared = validate(&req).unwrap();
        assert_eq!(prepared[0].url, "https://h/?q=a/b");
    }

    #[test]
    fn placeholder_may_be_in_host() {
        assert!(validate(&request("http://[PLACEHOLDER].example.com/", &["a"])).is_ok());
    }

    // --- validation: template ---

    #[test]
    fn rejects_empty_template() {
        let m = validation_message(validate(&request("   ", &["a"])));
        assert!(m.contains("required"), "{m}");
    }

    #[test]
    fn rejects_template_without_placeholder() {
        let m = validation_message(validate(&request("http://h/x", &["a"])));
        assert!(m.contains(PLACEHOLDER), "{m}");
        validation_message(validate(&request("http://h/[placeholder]", &["a"])));
    }

    #[test]
    fn rejects_non_absolute_or_non_http_template() {
        for t in [
            "/relative/[PLACEHOLDER]",
            "h/[PLACEHOLDER]",
            "ftp://h/[PLACEHOLDER]",
            "file:///tmp/[PLACEHOLDER]",
            "mailto:[PLACEHOLDER]",
            "http://exa mple.com/[PLACEHOLDER]",
        ] {
            let m = validation_message(validate(&request(t, &["a"])));
            assert!(m.contains("absolute"), "{t}: {m}");
        }
    }

    // --- validation: values ---

    #[test]
    fn rejects_zero_values() {
        validation_message(validate(&request("http://h/[PLACEHOLDER]", &[])));
        validation_message(validate(&request(
            "http://h/[PLACEHOLDER]",
            &["", "  ", "\r"],
        )));
    }

    #[test]
    fn accepts_max_values_and_rejects_more() {
        let values: Vec<String> = (0..MAX_VALUES).map(|i| i.to_string()).collect();
        let mut req = request("http://h/[PLACEHOLDER]", &[]);
        req.values = values.clone();
        assert_eq!(validate(&req).unwrap().len(), MAX_VALUES);

        req.values.push("one-more".into());
        let m = validation_message(validate(&req));
        assert_eq!(m, "Maximum 1,000 values per run");
    }

    #[test]
    fn value_limit_counts_after_processing() {
        let mut values: Vec<String> = (0..MAX_VALUES).map(|i| i.to_string()).collect();
        values.extend(std::iter::repeat(String::new()).take(50));
        let mut req = request("http://h/[PLACEHOLDER]", &[]);
        req.values = values;
        assert!(validate(&req).is_ok());
    }

    // --- validation: options ---

    #[test]
    fn concurrency_range() {
        for (c, ok) in [(0, false), (1, true), (50, true), (51, false)] {
            let mut req = request("http://h/[PLACEHOLDER]", &["a"]);
            req.options.concurrency = c;
            assert_eq!(validate(&req).is_ok(), ok, "concurrency {c}");
        }
    }

    #[test]
    fn delay_range() {
        for (d, ok) in [(0, true), (60_000, true), (60_001, false)] {
            let mut req = request("http://h/[PLACEHOLDER]", &["a"]);
            req.options.delay_ms = d;
            assert_eq!(validate(&req).is_ok(), ok, "delay {d}");
        }
    }

    #[test]
    fn timeout_range() {
        for (t, ok) in [(0, false), (1, true), (300, true), (301, false)] {
            let mut req = request("http://h/[PLACEHOLDER]", &["a"]);
            req.options.timeout_secs = t;
            assert_eq!(validate(&req).is_ok(), ok, "timeout {t}");
        }
    }

    // --- validation: headers ---

    fn with_header(name: &str, value: &str) -> RepeaterRequest {
        let mut req = request("http://h/[PLACEHOLDER]", &["a"]);
        req.options.headers = vec![HeaderPair {
            name: name.into(),
            value: value.into(),
        }];
        req
    }

    #[test]
    fn valid_headers_pass() {
        assert!(validate(&with_header("X-Test", "hello world")).is_ok());
        assert!(validate(&with_header("Authorization", "Bearer abc.def")).is_ok());
        assert!(validate(&with_header("x-utf8", "ção")).is_ok());
        assert!(validate(&with_header("X-Empty", "")).is_ok());
    }

    #[test]
    fn empty_header_names_are_ignored() {
        assert!(validate(&with_header("", "anything\r\n")).is_ok());
        assert!(validate(&with_header("   ", "x")).is_ok());
    }

    #[test]
    fn invalid_header_names_fail() {
        for name in ["Bad Name", "a:b", "x\u{e7}", "(x)", "a\nb"] {
            let m = validation_message(validate(&with_header(name, "v")));
            assert!(m.contains("header name"), "{name}: {m}");
        }
    }

    #[test]
    fn header_values_with_cr_or_lf_fail() {
        validation_message(validate(&with_header("X-A", "a\rb")));
        validation_message(validate(&with_header("X-A", "a\nb")));
        validation_message(validate(&with_header("X-A", "a\r\nInjected: 1")));
    }

    #[test]
    fn header_values_with_control_chars_fail() {
        validation_message(validate(&with_header("X-A", "a\u{0}b")));
        validation_message(validate(&with_header("X-A", "a\u{7f}b")));
    }

    #[test]
    fn default_user_agent_is_reported() {
        let (map, sent) = build_headers(&[HeaderPair {
            name: "X-A".into(),
            value: "1".into(),
        }]);
        assert_eq!(map.get("x-a").map(|v| v.as_bytes()), Some(&b"1"[..]));
        assert_eq!(
            sent,
            vec![
                HeaderPair {
                    name: "X-A".into(),
                    value: "1".into()
                },
                HeaderPair {
                    name: "User-Agent".into(),
                    value: DEFAULT_USER_AGENT.into()
                },
            ]
        );
    }

    #[test]
    fn custom_user_agent_overrides_default_case_insensitively() {
        let (map, sent) = build_headers(&[HeaderPair {
            name: "user-agent".into(),
            value: "mine".into(),
        }]);
        assert_eq!(
            map.get(header::USER_AGENT).map(|v| v.as_bytes()),
            Some(&b"mine"[..])
        );
        assert_eq!(
            sent,
            vec![HeaderPair {
                name: "user-agent".into(),
                value: "mine".into()
            }]
        );
    }

    #[test]
    fn duplicate_headers_are_all_sent() {
        let (map, sent) = build_headers(&[
            HeaderPair {
                name: "X-A".into(),
                value: "1".into(),
            },
            HeaderPair {
                name: "x-a".into(),
                value: "2".into(),
            },
            HeaderPair {
                name: "".into(),
                value: "ignored".into(),
            },
        ]);
        assert_eq!(map.get_all("x-a").iter().count(), 2);
        assert_eq!(sent.len(), 3); // two custom + default UA
    }

    // --- body decoding & summary ---

    #[test]
    fn decodes_text_and_binary() {
        assert_eq!(decode_body(b"hello".to_vec(), false), Some("hello".into()));
        assert_eq!(decode_body(Vec::new(), false), Some(String::new()));
        assert_eq!(decode_body(vec![0xff, 0xfe, 0x00], false), None);
        // incomplete sequence at the end of an untruncated body is binary
        assert_eq!(decode_body(vec![b'a', 0xc3], false), None);
    }

    #[test]
    fn truncated_body_cut_mid_character_is_text() {
        assert_eq!(decode_body(vec![b'a', 0xc3], true), Some("a".into()));
        // invalid bytes in the middle are still binary
        assert_eq!(decode_body(vec![0xff, b'a', 0xc3], true), None);
    }

    #[test]
    fn classify_rows() {
        let ok = RepeaterResult {
            status: Some(404),
            ..RepeaterResult::default()
        };
        let err = RepeaterResult {
            error: Some("x".into()),
            ..RepeaterResult::default()
        };
        let body_err = RepeaterResult {
            status: Some(200),
            error: Some("x".into()),
            ..RepeaterResult::default()
        };
        let cancelled = RepeaterResult {
            error: Some(CANCELLED_MESSAGE.into()),
            cancelled: true,
            ..RepeaterResult::default()
        };
        assert_eq!(classify(&ok), Outcome::Ok);
        assert_eq!(classify(&err), Outcome::Error);
        assert_eq!(classify(&body_err), Outcome::Error);
        assert_eq!(classify(&cancelled), Outcome::Cancelled);
    }

    #[test]
    fn tracker_claims_once_and_summarizes() {
        let t = Tracker::new(3);
        assert!(t.claim(0, Outcome::Ok));
        assert!(!t.claim(0, Outcome::Error));
        assert!(t.claim(1, Outcome::Cancelled));
        assert!(!t.claim(7, Outcome::Ok));
        assert!(t.is_finished(0));
        assert!(!t.is_finished(2));
        assert!(t.claim(2, Outcome::Error));
        assert_eq!(
            t.summary(5),
            RunSummary {
                total: 3,
                ok: 1,
                errors: 1,
                cancelled: 1,
                duration_ms: 5
            }
        );
    }

    #[tokio::test]
    async fn run_with_no_requests_emits_done() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink_events = Arc::clone(&events);
        let client = reqwest::Client::new();
        let summary = run(
            client,
            Vec::new(),
            &RepeaterOptions::default(),
            CancellationToken::new(),
            move |ev| sink_events.lock().unwrap().push(ev),
        )
        .await;
        assert_eq!(summary.total, 0);
        let events = events.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], RepeaterEvent::Done { .. }));
    }
}
