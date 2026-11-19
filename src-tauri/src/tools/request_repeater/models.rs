use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepeaterRequest {
    pub url_template: String,
    /// Raw lines; the backend applies trim / skip-empty / encode.
    pub values: Vec<String>,
    pub options: RepeaterOptions,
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
            url_encode: true,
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
    /// URL actually requested.
    pub url: String,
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
mod tests {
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
            url: "http://h/a%20b".into(),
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
                    "url": "http://h/a%20b",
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
}
