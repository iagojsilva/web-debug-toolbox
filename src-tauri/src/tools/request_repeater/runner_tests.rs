//! Unit tests for `runner.rs`.
//!
//! Project rule: tests live in their own `<file>_tests.rs` file, never inline. See CLAUDE.md.

use super::*;

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn request(template: &str, values: &[&str]) -> RepeaterRequest {
    RepeaterRequest {
        url_template: template.to_string(),
        method: HttpMethod::Get,
        body_template: None,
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
    let mut req = request("http://h/[PLACEHOLDER]", &["a b/c", "", " d "]);
    req.options.url_encode = true;
    let prepared = validate(&req).unwrap();
    assert_eq!(
        prepared,
        vec![
            PreparedRequest {
                index: 0,
                value: "a b/c".into(),
                method: HttpMethod::Get,
                url: "http://h/a%20b%2Fc".into(),
                body: None,
            },
            PreparedRequest {
                index: 1,
                value: "d".into(),
                method: HttpMethod::Get,
                url: "http://h/d".into(),
                body: None,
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
fn template_without_placeholder_is_one_request_and_ignores_values() {
    for values in [&["a", "b"][..], &[][..]] {
        let prepared = validate(&request("http://h/x?q=[placeholder]", values)).unwrap();
        assert_eq!(
            prepared,
            vec![PreparedRequest {
                index: 0,
                value: String::new(),
                method: HttpMethod::Get,
                url: "http://h/x?q=[placeholder]".into(),
                body: None,
            }]
        );
    }
    // Even more than the maximum number of values is fine: they are not used.
    let mut req = request("http://h/x", &[]);
    req.values = (0..MAX_VALUES + 5).map(|i| i.to_string()).collect();
    assert_eq!(validate(&req).unwrap().len(), 1);
}

#[test]
fn template_without_placeholder_must_still_be_absolute() {
    let m = validation_message(validate(&request("/relative", &[])));
    assert!(m.contains("absolute"), "{m}");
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
    let (map, sent) = build_headers(
        &[HeaderPair {
            name: "X-A".into(),
            value: "1".into(),
        }],
        None,
    );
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
    let (map, sent) = build_headers(
        &[HeaderPair {
            name: "user-agent".into(),
            value: "mine".into(),
        }],
        None,
    );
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
    let (map, sent) = build_headers(
        &[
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
        ],
        None,
    );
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

// --- POST ---

fn post(template: &str, body: Option<&str>, values: &[&str]) -> RepeaterRequest {
    let mut req = request(template, values);
    req.method = HttpMethod::Post;
    req.body_template = body.map(str::to_string);
    req
}

#[test]
fn post_substitutes_in_body_and_url_encodes_form_values() {
    let mut req = post("http://h/login", Some("user=[PLACEHOLDER]&x=1"), &["a b&c"]);
    req.options.url_encode = true;
    let prepared = validate(&req).unwrap();
    assert_eq!(prepared[0].method, HttpMethod::Post);
    assert_eq!(prepared[0].url, "http://h/login");
    assert_eq!(prepared[0].body.as_deref(), Some("user=a%20b%26c&x=1"));
}

#[test]
fn post_keeps_values_raw_in_non_form_bodies() {
    let mut req = post("http://h/api", Some(r#"{"q":"[PLACEHOLDER]"}"#), &["a b/c"]);
    req.options.headers = vec![HeaderPair {
        name: "content-type".into(),
        value: "application/json; charset=utf-8".into(),
    }];
    let prepared = validate(&req).unwrap();
    assert_eq!(prepared[0].body.as_deref(), Some(r#"{"q":"a b/c"}"#));
}

#[test]
fn post_body_values_raw_when_url_encoding_is_off() {
    let mut req = post("http://h/", Some("v=[PLACEHOLDER]"), &["a b"]);
    req.options.url_encode = false;
    assert_eq!(validate(&req).unwrap()[0].body.as_deref(), Some("v=a b"));
}

#[test]
fn form_content_type_detection() {
    assert!(is_form_content_type("application/x-www-form-urlencoded"));
    assert!(is_form_content_type(
        " Application/X-WWW-Form-Urlencoded ; charset=UTF-8"
    ));
    assert!(!is_form_content_type("application/json"));
    assert!(!is_form_content_type("multipart/form-data; boundary=x"));
}

#[test]
fn placeholder_may_be_only_in_the_url_or_only_in_the_body() {
    assert!(validate(&post("http://h/[PLACEHOLDER]", Some("static"), &["a"])).is_ok());
    assert!(validate(&post("http://h/", Some("[PLACEHOLDER]"), &["a"])).is_ok());
    assert!(validate(&post("http://h/[PLACEHOLDER]", None, &["a"])).is_ok());
    // No placeholder anywhere: one request with the body as written.
    let prepared = validate(&post("http://h/", Some("static"), &["a", "b"])).unwrap();
    assert_eq!(prepared.len(), 1);
    assert_eq!(prepared[0].body.as_deref(), Some("static"));
    assert_eq!(prepared[0].value, "");
}

#[test]
fn empty_post_body_sends_no_body() {
    let prepared = validate(&post("http://h/[PLACEHOLDER]", Some(""), &["a"])).unwrap();
    assert_eq!(prepared[0].body, None);
}

#[test]
fn get_ignores_the_body_template() {
    let mut req = request("http://h/", &["a"]);
    req.body_template = Some("[PLACEHOLDER]".into());
    // The body's placeholder doesn't count for GET: one plain request without a body.
    assert!(!uses_values(&req));
    let prepared = validate(&req).unwrap();
    assert_eq!((prepared.len(), prepared[0].body.as_ref()), (1, None));
    req.url_template = "http://h/[PLACEHOLDER]".into();
    assert_eq!(validate(&req).unwrap()[0].body, None);
}

#[test]
fn delete_sends_the_substituted_body() {
    let mut req = post(
        "http://h/items/[PLACEHOLDER]",
        Some("reason=[PLACEHOLDER]"),
        &["7"],
    );
    req.method = HttpMethod::Delete;
    let prepared = validate(&req).unwrap();
    assert_eq!(prepared[0].method, HttpMethod::Delete);
    assert_eq!(prepared[0].url, "http://h/items/7");
    assert_eq!(prepared[0].body.as_deref(), Some("reason=7"));

    // A placeholder only in the body counts for DELETE too.
    req.url_template = "http://h/items".into();
    assert!(uses_values(&req));
}

#[test]
fn put_and_patch_send_the_body_head_and_options_do_not() {
    for (method, sends) in [
        (HttpMethod::Put, true),
        (HttpMethod::Patch, true),
        (HttpMethod::Head, false),
        (HttpMethod::Options, false),
    ] {
        let mut req = post("http://h/x", Some("v=[PLACEHOLDER]"), &["1"]);
        req.method = method;
        let prepared = validate(&req).unwrap();
        assert_eq!(prepared[0].method, method);
        assert_eq!(prepared[0].body.is_some(), sends, "{method:?}");
        // A placeholder only in the body counts only when the body is sent.
        assert_eq!(uses_values(&req), sends, "{method:?}");
    }
}

#[test]
fn oversized_body_template_fails() {
    let big = format!("[PLACEHOLDER]{}", "x".repeat(MAX_BODY_TEMPLATE));
    let m = validation_message(validate(&post("http://h/", Some(&big), &["a"])));
    assert!(m.contains("1 MiB"), "{m}");
}

#[test]
fn default_content_type_is_added_only_without_a_custom_one() {
    let (map, sent) = build_headers(&[], Some(FORM_CONTENT_TYPE));
    assert_eq!(
        map.get(header::CONTENT_TYPE).map(|v| v.as_bytes()),
        Some(FORM_CONTENT_TYPE.as_bytes())
    );
    assert!(sent
        .iter()
        .any(|h| h.name == "Content-Type" && h.value == FORM_CONTENT_TYPE));

    let (map, sent) = build_headers(
        &[HeaderPair {
            name: "Content-Type".into(),
            value: "application/json".into(),
        }],
        Some(FORM_CONTENT_TYPE),
    );
    assert_eq!(map.get_all(header::CONTENT_TYPE).iter().count(), 1);
    assert_eq!(
        sent.iter()
            .filter(|h| h.name.eq_ignore_ascii_case("content-type"))
            .count(),
        1
    );
}

#[test]
fn url_encoding_is_off_by_default() {
    assert!(!RepeaterOptions::default().url_encode);
    let prepared = validate(&request("http://h/[PLACEHOLDER]", &["%2f%2e%2e%2f"])).unwrap();
    assert_eq!(prepared[0].url, "http://h/%2f%2e%2e%2f");
}
