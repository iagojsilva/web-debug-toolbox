//! Integration tests for fetching stylesheets for the HTML preview, against a wiremock server.

use web_debug_toolbox_lib::app_core::http::{build_client, ClientOptions};
use web_debug_toolbox_lib::app_core::settings::AppSettings;
use web_debug_toolbox_lib::tools::request_repeater::models::HeaderPair;
use web_debug_toolbox_lib::tools::request_repeater::stylesheets::{
    fetch_stylesheets, validate, StylesheetRequest, MAX_STYLESHEET_BYTES,
};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn css(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/css")
        .set_body_string(body)
}

async fn fetch(
    urls: Vec<String>,
    headers: Vec<HeaderPair>,
) -> Vec<(Option<String>, Option<String>)> {
    let req = StylesheetRequest {
        urls,
        headers: headers.clone(),
        accept_invalid_certs: false,
    };
    let urls = validate(&req).expect("valid request");
    let client = build_client(&ClientOptions::default(), &AppSettings::default()).expect("client");
    fetch_stylesheets(&client, urls, &headers)
        .await
        .into_iter()
        .map(|s| (s.css, s.error))
        .collect()
}

#[tokio::test]
async fn fetches_in_order_and_reports_errors_per_sheet() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/a.css"))
        .respond_with(css("a{color:red}"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/b.css"))
        .respond_with(css("b{color:blue}"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/missing.css"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;

    let base = server.uri();
    let out = fetch(
        vec![
            format!("{base}/b.css"),
            format!("{base}/missing.css"),
            format!("{base}/a.css"),
        ],
        vec![],
    )
    .await;
    assert_eq!(out[0], (Some("b{color:blue}".into()), None));
    assert_eq!(out[1], (None, Some("HTTP 404".into())));
    assert_eq!(out[2], (Some("a{color:red}".into()), None));
}

#[tokio::test]
async fn inlines_imports_relative_to_the_sheet() {
    let server = MockServer::start().await;
    Mock::given(path("/css/main.css"))
        .respond_with(css(
            "@import \"parts/base.css\";\n@import url(/print.css) print;\nmain{}",
        ))
        .mount(&server)
        .await;
    Mock::given(path("/css/parts/base.css"))
        .respond_with(css("@import 'deep.css';base{}"))
        .mount(&server)
        .await;
    Mock::given(path("/css/parts/deep.css"))
        .respond_with(css("deep{}"))
        .mount(&server)
        .await;
    Mock::given(path("/print.css"))
        .respond_with(css("p{}"))
        .mount(&server)
        .await;

    let out = fetch(vec![format!("{}/css/main.css", server.uri())], vec![]).await;
    assert_eq!(
        out[0].0.as_deref(),
        Some("deep{}base{}\n@media print {\np{}\n}\nmain{}")
    );
}

#[tokio::test]
async fn failed_import_becomes_a_comment() {
    let server = MockServer::start().await;
    Mock::given(path("/main.css"))
        .respond_with(css("@import \"gone.css\";x{}"))
        .mount(&server)
        .await;
    Mock::given(path("/gone.css"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;

    let out = fetch(vec![format!("{}/main.css", server.uri())], vec![]).await;
    assert_eq!(
        out[0].0.as_deref(),
        Some("/* @import gone.css failed: HTTP 500 */x{}")
    );
}

#[tokio::test]
async fn import_cycles_stop_at_the_depth_limit() {
    let server = MockServer::start().await;
    Mock::given(path("/loop.css"))
        .respond_with(css("@import \"loop.css\";l{}"))
        .mount(&server)
        .await;

    let out = fetch(vec![format!("{}/loop.css", server.uri())], vec![]).await;
    let text = out[0].0.clone().expect("css");
    assert_eq!(text.matches("l{}").count(), 4); // top level + 3 levels of imports
}

#[tokio::test]
async fn sends_the_given_headers() {
    let server = MockServer::start().await;
    Mock::given(path("/private.css"))
        .and(header("cookie", "session=abc"))
        .respond_with(css("ok{}"))
        .mount(&server)
        .await;

    let out = fetch(
        vec![format!("{}/private.css", server.uri())],
        vec![HeaderPair {
            name: "Cookie".into(),
            value: "session=abc".into(),
        }],
    )
    .await;
    assert_eq!(out[0].0.as_deref(), Some("ok{}"));
}

#[tokio::test]
async fn rejects_oversized_sheets() {
    let server = MockServer::start().await;
    Mock::given(path("/huge.css"))
        .respond_with(css(&"a".repeat(MAX_STYLESHEET_BYTES + 1)))
        .mount(&server)
        .await;

    let out = fetch(vec![format!("{}/huge.css", server.uri())], vec![]).await;
    assert!(out[0].0.is_none());
    assert!(out[0].1.as_deref().unwrap_or("").contains("larger than"));
}
