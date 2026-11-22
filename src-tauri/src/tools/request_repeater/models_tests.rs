//! Unit tests for `models.rs`.
//!
//! Project rule: tests live in their own `<file>_tests.rs` file, never inline. See CLAUDE.md.

use super::*;
use serde_json::json;

#[test]
fn started_event_shape() {
    let v = serde_json::to_value(RepeaterEvent::Started { index: 0 }).unwrap();
    assert_eq!(v, json!({ "type": "started", "index": 0 }));
}

#[test]
fn finished_event_shape() {
    let result = RepeaterResult {
        value: "a b".into(),
        method: "POST".into(),
        url: "http://h/a%20b".into(),
        request_body: Some("v=a%20b".into()),
        final_url: Some("http://h/a%20b".into()),
        status: Some(200),
        duration_ms: 12,
        size_bytes: Some(2),
        content_type: Some("text/plain".into()),
        request_headers: vec![HeaderPair {
            name: "User-Agent".into(),
            value: "x".into(),
        }],
        response_headers: vec![],
        body: Some("ok".into()),
        is_binary: false,
        truncated: false,
        error: None,
        cancelled: false,
    };
    let v = serde_json::to_value(RepeaterEvent::Finished { index: 3, result }).unwrap();
    assert_eq!(
        v,
        json!({
            "type": "finished",
            "index": 3,
            "result": {
                "value": "a b",
                "method": "POST",
                "url": "http://h/a%20b",
                "requestBody": "v=a%20b",
                "finalUrl": "http://h/a%20b",
                "status": 200,
                "durationMs": 12,
                "sizeBytes": 2,
                "contentType": "text/plain",
                "requestHeaders": [{ "name": "User-Agent", "value": "x" }],
                "responseHeaders": [],
                "body": "ok",
                "isBinary": false,
                "truncated": false,
                "error": null,
                "cancelled": false
            }
        })
    );
}

#[test]
fn done_event_shape() {
    let summary = RunSummary {
        total: 3,
        ok: 1,
        errors: 1,
        cancelled: 1,
        duration_ms: 99,
    };
    let v = serde_json::to_value(RepeaterEvent::Done { summary }).unwrap();
    assert_eq!(
        v,
        json!({
            "type": "done",
            "summary": { "total": 3, "ok": 1, "errors": 1, "cancelled": 1, "durationMs": 99 }
        })
    );
}

#[test]
fn request_deserializes_from_camel_case() {
    let req: RepeaterRequest = serde_json::from_value(json!({
        "urlTemplate": "http://h/[PLACEHOLDER]",
        "values": ["a", "b"],
        "options": {
            "concurrency": 2,
            "delayMs": 100,
            "timeoutSecs": 5,
            "urlEncode": true,
            "trimValues": false,
            "skipEmpty": true,
            "followRedirects": false,
            "acceptInvalidCerts": true,
            "headers": [{ "name": "X-A", "value": "1" }]
        }
    }))
    .unwrap();
    assert_eq!(req.url_template, "http://h/[PLACEHOLDER]");
    assert_eq!(req.values, vec!["a", "b"]);
    assert_eq!(req.options.concurrency, 2);
    assert_eq!(req.options.delay_ms, 100);
    assert_eq!(req.options.timeout_secs, 5);
    assert!(!req.options.trim_values);
    assert!(!req.options.follow_redirects);
    assert!(req.options.accept_invalid_certs);
    assert_eq!(
        req.options.headers,
        vec![HeaderPair {
            name: "X-A".into(),
            value: "1".into()
        }]
    );
}

#[test]
fn request_method_and_body_are_optional_in_json() {
    let req: RepeaterRequest = serde_json::from_value(json!({
        "urlTemplate": "http://h/[PLACEHOLDER]",
        "values": ["a"],
        "options": {
            "concurrency": 1, "delayMs": 0, "timeoutSecs": 5, "urlEncode": true,
            "trimValues": true, "skipEmpty": true, "followRedirects": true,
            "acceptInvalidCerts": false, "headers": []
        }
    }))
    .unwrap();
    assert_eq!(req.method, HttpMethod::Get);
    assert_eq!(req.body_template, None);

    let m: HttpMethod = serde_json::from_value(json!("POST")).unwrap();
    assert_eq!(m, HttpMethod::Post);
    let m: HttpMethod = serde_json::from_value(json!("DELETE")).unwrap();
    assert_eq!((m, m.as_str()), (HttpMethod::Delete, "DELETE"));
    assert!(serde_json::from_value::<HttpMethod>(json!("TRACE")).is_err());
    assert!(serde_json::from_value::<HttpMethod>(json!("put")).is_err());
    for (name, method, body) in [
        ("GET", HttpMethod::Get, false),
        ("POST", HttpMethod::Post, true),
        ("PUT", HttpMethod::Put, true),
        ("PATCH", HttpMethod::Patch, true),
        ("DELETE", HttpMethod::Delete, true),
        ("HEAD", HttpMethod::Head, false),
        ("OPTIONS", HttpMethod::Options, false),
    ] {
        let m: HttpMethod = serde_json::from_value(json!(name)).unwrap();
        assert_eq!((m, m.as_str(), m.has_body()), (method, name, body));
        assert_eq!(reqwest::Method::from(m).as_str(), name);
    }
}
