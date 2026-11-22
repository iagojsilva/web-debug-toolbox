//! Integration tests for the Swapper sender against a wiremock server.

use std::io::Write;

use web_debug_toolbox_lib::app_core::http::{build_client, ClientOptions};
use web_debug_toolbox_lib::app_core::settings::AppSettings;
use web_debug_toolbox_lib::tools::proxy::models::HeaderPair;
use web_debug_toolbox_lib::tools::swapper::models::SwapperRequest;
use web_debug_toolbox_lib::tools::swapper::sender::{send, validate, TIMEOUT};
use wiremock::matchers::{body_string, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn client(follow_redirects: bool) -> reqwest::Client {
    build_client(
        &ClientOptions {
            timeout: TIMEOUT,
            follow_redirects,
            accept_invalid_certs: false,
        },
        &AppSettings::default(),
    )
    .unwrap()
}

fn request(
    method: &str,
    url: String,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> SwapperRequest {
    SwapperRequest {
        method: method.into(),
        url,
        headers: headers
            .iter()
            .map(|(n, v)| HeaderPair {
                name: (*n).into(),
                value: (*v).into(),
            })
            .collect(),
        body: body.map(str::to_string),
        follow_redirects: false,
        accept_invalid_certs: false,
    }
}

#[tokio::test]
async fn sends_the_exact_request_and_records_the_response() {
    let server = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path("/users/7"))
        .and(query_param("view", "full"))
        .and(header("cookie", "session=bob"))
        .and(header("x-csrf", "t2"))
        .and(body_string(r#"{"role":"admin"}"#))
        .respond_with(
            ResponseTemplate::new(403)
                .insert_header("content-type", "application/json")
                .set_body_string(r#"{"error":"forbidden"}"#),
        )
        .expect(1)
        .mount(&server)
        .await;

    let req = request(
        "PATCH",
        format!("{}/users/7?view=full", server.uri()),
        &[
            ("Cookie", "session=bob"),
            ("X-CSRF", "t2"),
            ("Accept-Encoding", "gzip, br"),
        ],
        Some(r#"{"role":"admin"}"#),
    );
    let r = send(&client(false), validate(&req).unwrap()).await;
    assert_eq!(r.error, None);
    let resp = r.response.unwrap();
    assert_eq!(resp.status, 403);
    assert_eq!(resp.body.text.as_deref(), Some(r#"{"error":"forbidden"}"#));
    assert!(r.sent_headers.iter().any(|h| h.name == "user-agent"));
    assert!(!r.sent_headers.iter().any(|h| h.name == "accept-encoding"));
}

#[tokio::test]
async fn compressed_responses_are_decoded() {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(b"hello").unwrap();
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-encoding", "gzip")
                .set_body_bytes(gz.finish().unwrap()),
        )
        .mount(&server)
        .await;
    let req = request("GET", format!("{}/", server.uri()), &[], None);
    let r = send(&client(false), validate(&req).unwrap()).await;
    assert_eq!(r.response.unwrap().body.text.as_deref(), Some("hello"));
}

#[tokio::test]
async fn redirects_follow_only_when_asked() {
    let server = MockServer::start().await;
    Mock::given(path("/old"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", "/new"))
        .mount(&server)
        .await;
    Mock::given(path("/new"))
        .respond_with(ResponseTemplate::new(200).set_body_string("new"))
        .mount(&server)
        .await;
    let req = request("GET", format!("{}/old", server.uri()), &[], None);

    let r = send(&client(false), validate(&req).unwrap()).await;
    assert_eq!(r.response.unwrap().status, 302);

    let r = send(&client(true), validate(&req).unwrap()).await;
    assert_eq!(r.response.unwrap().status, 200);
    assert_eq!(r.final_url, Some(format!("{}/new", server.uri())));
}

#[tokio::test]
async fn network_errors_are_reported_not_thrown() {
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let req = request("GET", format!("http://127.0.0.1:{port}/"), &[], None);
    let r = send(&client(false), validate(&req).unwrap()).await;
    assert!(r.response.is_none());
    assert!(r.error.is_some());
}
