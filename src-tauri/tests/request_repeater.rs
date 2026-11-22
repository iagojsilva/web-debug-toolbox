//! Integration tests for the Request Repeater runner, against a wiremock server.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tokio_util::sync::CancellationToken;
use web_debug_toolbox_lib::app_core::http::{build_client, ClientOptions, USER_AGENT};
use web_debug_toolbox_lib::app_core::settings::AppSettings;
use web_debug_toolbox_lib::tools::request_repeater::models::{
    HeaderPair, HttpMethod, RepeaterEvent, RepeaterOptions, RepeaterRequest, RepeaterResult,
    RunSummary,
};
use web_debug_toolbox_lib::tools::request_repeater::runner::{run, validate, BODY_CAP};
use wiremock::matchers::{body_string, header, method, path};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

type Events = Arc<Mutex<Vec<(Instant, RepeaterEvent)>>>;

fn request(template: String, values: &[&str], options: RepeaterOptions) -> RepeaterRequest {
    RepeaterRequest {
        url_template: template,
        method: Default::default(),
        body_template: None,
        values: values.iter().map(|v| v.to_string()).collect(),
        options,
    }
}

/// Validates, builds the client like the command does, and starts the run.
/// Returns the events collector and the run future's handle.
fn start(
    req: RepeaterRequest,
    cancel: CancellationToken,
) -> (Events, tokio::task::JoinHandle<RunSummary>) {
    let prepared = validate(&req).expect("request should be valid");
    let client = build_client(
        &ClientOptions {
            timeout: Duration::from_secs(req.options.timeout_secs),
            follow_redirects: req.options.follow_redirects,
            accept_invalid_certs: req.options.accept_invalid_certs,
        },
        &AppSettings::default(),
    )
    .expect("client should build");

    let events: Events = Arc::new(Mutex::new(Vec::new()));
    let sink_events = Arc::clone(&events);
    let sink = move |event: RepeaterEvent| {
        sink_events.lock().unwrap().push((Instant::now(), event));
    };
    let options = req.options;
    let handle = tokio::spawn(async move { run(client, prepared, &options, cancel, sink).await });
    (events, handle)
}

async fn run_to_end(req: RepeaterRequest) -> (RunSummary, Vec<(Instant, RepeaterEvent)>) {
    let (events, handle) = start(req, CancellationToken::new());
    let summary = tokio::time::timeout(Duration::from_secs(30), handle)
        .await
        .expect("run should finish")
        .expect("run task should not panic");
    let events = events.lock().unwrap().clone();
    (summary, events)
}

fn finished(events: &[(Instant, RepeaterEvent)]) -> BTreeMap<usize, RepeaterResult> {
    let mut map = BTreeMap::new();
    for (_, event) in events {
        if let RepeaterEvent::Finished { index, result } = event {
            assert!(
                map.insert(*index, result.clone()).is_none(),
                "index {index} finished twice"
            );
        }
    }
    map
}

fn started_times(events: &[(Instant, RepeaterEvent)]) -> Vec<(usize, Instant)> {
    events
        .iter()
        .filter_map(|(t, e)| match e {
            RepeaterEvent::Started { index } => Some((*index, *t)),
            _ => None,
        })
        .collect()
}

fn done_summary(events: &[(Instant, RepeaterEvent)]) -> RunSummary {
    match events.last() {
        Some((_, RepeaterEvent::Done { summary })) => summary.clone(),
        other => panic!("last event should be Done, got {other:?}"),
    }
}

fn template(server: &MockServer) -> String {
    format!("{}/[PLACEHOLDER]", server.uri())
}

#[tokio::test(flavor = "multi_thread")]
async fn reports_200_404_500() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/ok"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(r#"{"hello":"world"}"#, "application/json"),
        )
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/missing"))
        .respond_with(ResponseTemplate::new(404).set_body_string("not found"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/boom"))
        .respond_with(ResponseTemplate::new(500).set_body_string("error"))
        .expect(1)
        .mount(&server)
        .await;

    let req = request(
        template(&server),
        &["ok", "missing", "boom"],
        RepeaterOptions::default(),
    );
    let (summary, events) = run_to_end(req).await;

    let results = finished(&events);
    assert_eq!(results.len(), 3);
    assert_eq!(started_times(&events).len(), 3);

    let ok = &results[&0];
    assert_eq!(ok.value, "ok");
    assert_eq!(ok.url, format!("{}/ok", server.uri()));
    assert_eq!(ok.status, Some(200));
    assert_eq!(ok.body.as_deref(), Some(r#"{"hello":"world"}"#));
    assert_eq!(ok.size_bytes, Some(17));
    assert_eq!(ok.content_type.as_deref(), Some("application/json"));
    assert!(!ok.is_binary);
    assert!(!ok.truncated);
    assert!(ok.error.is_none());
    assert!(!ok.cancelled);
    assert!(ok
        .response_headers
        .iter()
        .any(|h| h.name == "content-type" && h.value == "application/json"));

    assert_eq!(results[&1].status, Some(404));
    assert_eq!(results[&1].body.as_deref(), Some("not found"));
    assert_eq!(results[&2].status, Some(500));

    assert_eq!(summary.total, 3);
    assert_eq!(summary.ok, 3);
    assert_eq!(summary.errors, 0);
    assert_eq!(summary.cancelled, 0);
    assert_eq!(done_summary(&events), summary);
}

#[tokio::test(flavor = "multi_thread")]
async fn sends_encoded_urls() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/a%20b%2Fc"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;

    let options = RepeaterOptions {
        url_encode: true,
        ..RepeaterOptions::default()
    };
    let req = request(template(&server), &["a b/c"], options);
    let (_, events) = run_to_end(req).await;
    let result = &finished(&events)[&0];
    assert_eq!(result.value, "a b/c");
    assert_eq!(result.url, format!("{}/a%20b%2Fc", server.uri()));
    assert_eq!(result.status, Some(200));
}

#[tokio::test(flavor = "multi_thread")]
async fn follows_redirects_and_sets_final_url() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/start"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", "/final"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/final"))
        .respond_with(ResponseTemplate::new(200).set_body_string("landed"))
        .mount(&server)
        .await;

    let req = request(template(&server), &["start"], RepeaterOptions::default());
    let (_, events) = run_to_end(req).await;
    let result = &finished(&events)[&0];
    assert_eq!(result.status, Some(200));
    assert_eq!(result.body.as_deref(), Some("landed"));
    assert_eq!(result.url, format!("{}/start", server.uri()));
    assert_eq!(result.final_url, Some(format!("{}/final", server.uri())));
}

#[tokio::test(flavor = "multi_thread")]
async fn does_not_follow_redirects_when_disabled() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/start"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", "/final"))
        .mount(&server)
        .await;

    let options = RepeaterOptions {
        follow_redirects: false,
        ..RepeaterOptions::default()
    };
    let req = request(template(&server), &["start"], options);
    let (_, events) = run_to_end(req).await;
    let result = &finished(&events)[&0];
    assert_eq!(result.status, Some(302));
    assert_eq!(result.final_url, Some(format!("{}/start", server.uri())));
}

#[tokio::test(flavor = "multi_thread")]
async fn timeout_gives_error_row_and_run_continues() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/slow"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(3)))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/fast"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;

    let options = RepeaterOptions {
        timeout_secs: 1,
        ..RepeaterOptions::default()
    };
    let req = request(template(&server), &["slow", "fast"], options);
    let (summary, events) = run_to_end(req).await;
    let results = finished(&events);

    let slow = &results[&0];
    assert_eq!(slow.status, None);
    assert!(!slow.cancelled);
    let err = slow.error.as_deref().unwrap_or_default();
    assert!(err.contains("timeout after 1s"), "unexpected error: {err}");

    assert_eq!(results[&1].status, Some(200));
    assert_eq!(summary.ok, 1);
    assert_eq!(summary.errors, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn connection_refused_gives_error_row() {
    // Bind then drop a listener to get a local port that is (very likely) closed.
    let port = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let req = request(
        format!("http://127.0.0.1:{port}/[PLACEHOLDER]"),
        &["a", "b"],
        RepeaterOptions::default(),
    );
    let (summary, events) = run_to_end(req).await;
    let results = finished(&events);
    assert_eq!(results.len(), 2);
    for result in results.values() {
        assert_eq!(result.status, None);
        assert!(result.error.as_deref().is_some_and(|e| !e.is_empty()));
        assert!(!result.cancelled);
    }
    assert_eq!(summary.errors, 2);
}

/// Records the arrival time of each request; responds after a delay.
struct ArrivalRecorder {
    arrivals: Arc<Mutex<Vec<Instant>>>,
    delay: Duration,
}

impl Respond for ArrivalRecorder {
    fn respond(&self, _request: &Request) -> ResponseTemplate {
        self.arrivals.lock().unwrap().push(Instant::now());
        ResponseTemplate::new(200)
            .set_body_string("ok")
            .set_delay(self.delay)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn concurrency_limit_holds() {
    let server = MockServer::start().await;
    let arrivals = Arc::new(Mutex::new(Vec::new()));
    let response_delay = Duration::from_millis(300);
    Mock::given(method("GET"))
        .respond_with(ArrivalRecorder {
            arrivals: Arc::clone(&arrivals),
            delay: response_delay,
        })
        .expect(6)
        .mount(&server)
        .await;

    let options = RepeaterOptions {
        concurrency: 2,
        ..RepeaterOptions::default()
    };
    let values = ["1", "2", "3", "4", "5", "6"];
    let req = request(template(&server), &values, options);
    let (summary, events) = run_to_end(req).await;
    assert_eq!(summary.ok, 6);

    // Client side: Started/Finished ordering never shows more than 2 in flight.
    let mut in_flight = 0usize;
    let mut max_in_flight = 0usize;
    for (_, event) in &events {
        match event {
            RepeaterEvent::Started { .. } => {
                in_flight += 1;
                max_in_flight = max_in_flight.max(in_flight);
            }
            RepeaterEvent::Finished { .. } => in_flight = in_flight.saturating_sub(1),
            RepeaterEvent::Done { .. } => {}
        }
    }
    assert!(max_in_flight <= 2, "max in flight was {max_in_flight}");
    assert_eq!(max_in_flight, 2, "concurrency 2 should actually be used");

    // Server side: with at most 2 in flight, the 3rd request can only arrive
    // after one of the previous two got its (delayed) response.
    let mut arrivals = arrivals.lock().unwrap().clone();
    arrivals.sort();
    assert_eq!(arrivals.len(), 6);
    let tolerance = Duration::from_millis(20);
    for window in arrivals.windows(3) {
        let gap = window[2].duration_since(window[0]);
        assert!(
            gap + tolerance >= response_delay,
            "3 requests in flight at once: gap {gap:?}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn delay_spacing_holds() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200))
        .expect(5)
        .mount(&server)
        .await;

    let options = RepeaterOptions {
        delay_ms: 200,
        concurrency: 5,
        ..RepeaterOptions::default()
    };
    let req = request(template(&server), &["1", "2", "3", "4", "5"], options);
    let (summary, events) = run_to_end(req).await;
    assert_eq!(summary.ok, 5);

    let starts = started_times(&events);
    assert_eq!(starts.len(), 5);
    // Dispatched in input order.
    let order: Vec<usize> = starts.iter().map(|(i, _)| *i).collect();
    assert_eq!(order, vec![0, 1, 2, 3, 4]);
    for pair in starts.windows(2) {
        let gap = pair[1].1.duration_since(pair[0].1);
        assert!(
            gap >= Duration::from_millis(190),
            "starts only {gap:?} apart"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_marks_remaining_rows_cancelled() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(10)))
        .mount(&server)
        .await;

    let options = RepeaterOptions {
        concurrency: 2,
        timeout_secs: 30,
        ..RepeaterOptions::default()
    };
    let values = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "10"];
    let req = request(template(&server), &values, options);
    let cancel = CancellationToken::new();
    let (events, handle) = start(req, cancel.clone());

    tokio::time::sleep(Duration::from_millis(300)).await;
    let cancelled_at = Instant::now();
    cancel.cancel();

    let summary = tokio::time::timeout(Duration::from_secs(2), handle)
        .await
        .expect("run should stop quickly after cancel")
        .expect("run task should not panic");
    assert!(cancelled_at.elapsed() < Duration::from_secs(1));

    let events = events.lock().unwrap().clone();
    let results = finished(&events);
    assert_eq!(
        results.len(),
        values.len(),
        "every row gets a Finished event"
    );
    for (index, result) in &results {
        assert!(result.cancelled, "row {index} should be cancelled");
        assert_eq!(result.error.as_deref(), Some("cancelled"));
        assert_eq!(result.status, None);
        assert_eq!(result.value, values[*index]);
        assert_eq!(result.url, format!("{}/{}", server.uri(), values[*index]));
    }
    // Only the 2 in-flight requests were ever started.
    assert_eq!(started_times(&events).len(), 2);

    assert_eq!(summary.total, values.len());
    assert_eq!(summary.cancelled, values.len());
    assert_eq!(summary.ok, 0);
    assert_eq!(summary.errors, 0);
    assert_eq!(done_summary(&events), summary);
}

#[tokio::test(flavor = "multi_thread")]
async fn large_body_is_truncated_with_full_size() {
    let server = MockServer::start().await;
    let full_len = BODY_CAP + 5_000;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![b'a'; full_len]))
        .mount(&server)
        .await;

    let req = request(template(&server), &["big"], RepeaterOptions::default());
    let (_, events) = run_to_end(req).await;
    let result = &finished(&events)[&0];
    assert_eq!(result.status, Some(200));
    assert_eq!(result.size_bytes, Some(full_len as u64));
    assert!(result.truncated);
    assert!(!result.is_binary);
    assert_eq!(result.body.as_ref().map(|b| b.len()), Some(BODY_CAP));
}

#[tokio::test(flavor = "multi_thread")]
async fn binary_body_is_flagged() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![0xff, 0xfe, 0x00, 0x01]))
        .mount(&server)
        .await;

    let req = request(template(&server), &["bin"], RepeaterOptions::default());
    let (_, events) = run_to_end(req).await;
    let result = &finished(&events)[&0];
    assert!(result.is_binary);
    assert!(result.body.is_none());
    assert_eq!(result.size_bytes, Some(4));
    assert!(!result.truncated);
}

#[tokio::test(flavor = "multi_thread")]
async fn sends_custom_headers_and_default_user_agent() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/h"))
        .and(header("x-custom", "hello"))
        .and(header("user-agent", USER_AGENT))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;

    let options = RepeaterOptions {
        headers: vec![
            HeaderPair {
                name: "X-Custom".into(),
                value: "hello".into(),
            },
            HeaderPair {
                name: "".into(),
                value: "ignored".into(),
            },
        ],
        ..RepeaterOptions::default()
    };
    let req = request(template(&server), &["h"], options);
    let (_, events) = run_to_end(req).await;
    let result = &finished(&events)[&0];
    // Unmatched requests get 404 from wiremock, so 200 proves the headers were sent.
    assert_eq!(result.status, Some(200));
    assert_eq!(
        result.request_headers,
        vec![
            HeaderPair {
                name: "X-Custom".into(),
                value: "hello".into()
            },
            HeaderPair {
                name: "User-Agent".into(),
                value: USER_AGENT.into()
            },
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn custom_user_agent_overrides_default() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(header("user-agent", "my-agent/1.0"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&server)
        .await;

    let options = RepeaterOptions {
        headers: vec![HeaderPair {
            name: "user-agent".into(),
            value: "my-agent/1.0".into(),
        }],
        ..RepeaterOptions::default()
    };
    let req = request(template(&server), &["ua"], options);
    let (_, events) = run_to_end(req).await;
    let result = &finished(&events)[&0];
    assert_eq!(result.status, Some(200));
    assert_eq!(
        result.request_headers,
        vec![HeaderPair {
            name: "user-agent".into(),
            value: "my-agent/1.0".into()
        }]
    );
}

// --- POST ---

fn finished_results(events: &[(Instant, RepeaterEvent)]) -> Vec<RepeaterResult> {
    let mut out: Vec<(usize, RepeaterResult)> = events
        .iter()
        .filter_map(|(_, e)| match e {
            RepeaterEvent::Finished { index, result } => Some((*index, result.clone())),
            _ => None,
        })
        .collect();
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, r)| r).collect()
}

#[tokio::test]
async fn post_sends_substituted_form_body_with_default_content_type() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/login"))
        .and(header("content-type", "application/x-www-form-urlencoded"))
        .and(body_string("user=admin&pass=a%20b"))
        .respond_with(ResponseTemplate::new(200).set_body_string("welcome"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/login"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&server)
        .await;

    let mut req = request(
        format!("{}/login", server.uri()),
        &["a b", "wrong"],
        RepeaterOptions {
            url_encode: true,
            ..RepeaterOptions::default()
        },
    );
    req.method = HttpMethod::Post;
    req.body_template = Some("user=admin&pass=[PLACEHOLDER]".into());
    let (summary, events) = run_to_end(req).await;
    assert_eq!(summary.ok, 2);

    let results = finished_results(&events);
    assert_eq!(results[0].status, Some(200));
    assert_eq!(results[0].method, "POST");
    assert_eq!(
        results[0].request_body.as_deref(),
        Some("user=admin&pass=a%20b")
    );
    assert!(results[0]
        .request_headers
        .iter()
        .any(|h| h.name == "Content-Type" && h.value == "application/x-www-form-urlencoded"));
    assert_eq!(results[1].status, Some(401));
    assert_eq!(
        results[1].request_body.as_deref(),
        Some("user=admin&pass=wrong")
    );
}

#[tokio::test]
async fn post_json_body_keeps_custom_content_type_and_raw_values() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/items/7"))
        .and(header("content-type", "application/json"))
        .and(body_string(r#"{"name":"a b/c"}"#))
        .respond_with(ResponseTemplate::new(201))
        .expect(1)
        .mount(&server)
        .await;

    let options = RepeaterOptions {
        headers: vec![HeaderPair {
            name: "Content-Type".into(),
            value: "application/json".into(),
        }],
        ..RepeaterOptions::default()
    };
    let mut req = request(format!("{}/api/items/7", server.uri()), &["a b/c"], options);
    req.method = HttpMethod::Post;
    req.body_template = Some(r#"{"name":"[PLACEHOLDER]"}"#.into());
    let (summary, events) = run_to_end(req).await;
    assert_eq!(summary.ok, 1);
    assert_eq!(finished_results(&events)[0].status, Some(201));
}

#[tokio::test]
async fn delete_requests_are_sent_per_value() {
    let server = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path("/items/1"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/items/2"))
        .and(body_string("force=true"))
        .respond_with(ResponseTemplate::new(404))
        .expect(1)
        .mount(&server)
        .await;

    let mut req = request(
        format!("{}/items/[PLACEHOLDER]", server.uri()),
        &["1"],
        RepeaterOptions::default(),
    );
    req.method = HttpMethod::Delete;
    let (summary, events) = run_to_end(req.clone()).await;
    assert_eq!(summary.ok, 1);
    let r = &finished_results(&events)[0];
    assert_eq!((r.method.as_str(), r.status), ("DELETE", Some(204)));
    assert_eq!(r.request_body, None);

    req.values = vec!["2".into()];
    req.body_template = Some("force=true".into());
    let (_, events) = run_to_end(req).await;
    let r = &finished_results(&events)[0];
    assert_eq!(r.status, Some(404));
    assert_eq!(r.request_body.as_deref(), Some("force=true"));
}

#[tokio::test]
async fn put_patch_head_and_options_are_sent_with_their_method() {
    let server = MockServer::start().await;
    for m in ["PUT", "PATCH"] {
        Mock::given(method(m))
            .and(path("/items/7"))
            .and(body_string("name=x"))
            .respond_with(ResponseTemplate::new(200).set_body_string(m))
            .expect(1)
            .mount(&server)
            .await;
    }
    Mock::given(method("HEAD"))
        .respond_with(ResponseTemplate::new(200).insert_header("x-head", "1"))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("OPTIONS"))
        .respond_with(ResponseTemplate::new(204).insert_header("allow", "GET, PUT"))
        .expect(1)
        .mount(&server)
        .await;

    for (m, status, body) in [
        (HttpMethod::Put, 200, Some("PUT")),
        (HttpMethod::Patch, 200, Some("PATCH")),
        (HttpMethod::Head, 200, None),
        (HttpMethod::Options, 204, None),
    ] {
        let mut req = request(
            format!("{}/items/[PLACEHOLDER]", server.uri()),
            &["7"],
            RepeaterOptions::default(),
        );
        req.method = m;
        req.body_template = Some("name=x".into());
        let (summary, events) = run_to_end(req).await;
        assert_eq!(summary.ok, 1, "{m:?}");
        let r = &finished_results(&events)[0];
        assert_eq!((r.method.as_str(), r.status), (m.as_str(), Some(status)));
        assert_eq!(r.request_body.is_some(), m.has_body());
        if let Some(b) = body {
            assert_eq!(r.body.as_deref(), Some(b));
        }
    }
}

#[tokio::test]
async fn get_results_report_the_method_and_no_body() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let req = request(
        format!("{}/[PLACEHOLDER]", server.uri()),
        &["a"],
        RepeaterOptions::default(),
    );
    let (_, events) = run_to_end(req).await;
    let r = &finished_results(&events)[0];
    assert_eq!(r.method, "GET");
    assert_eq!(r.request_body, None);
}

#[tokio::test]
async fn without_placeholder_sends_a_single_request() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/ping"))
        .and(body_string("hello"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    let mut req = request(
        format!("{}/ping", server.uri()),
        &["ignored", "also ignored"],
        RepeaterOptions::default(),
    );
    req.method = HttpMethod::Post;
    req.body_template = Some("hello".into());
    let (summary, events) = run_to_end(req).await;
    assert_eq!((summary.total, summary.ok), (1, 1));
    let r = &finished_results(&events)[0];
    assert_eq!(r.status, Some(204));
    assert_eq!(r.value, "");
}
