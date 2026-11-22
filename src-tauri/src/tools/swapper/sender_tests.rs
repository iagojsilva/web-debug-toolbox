use super::*;

fn req(method: &str, url: &str, headers: &[(&str, &str)]) -> SwapperRequest {
    SwapperRequest {
        method: method.into(),
        url: url.into(),
        headers: headers
            .iter()
            .map(|(n, v)| HeaderPair {
                name: (*n).into(),
                value: (*v).into(),
            })
            .collect(),
        body: None,
        follow_redirects: false,
        accept_invalid_certs: false,
    }
}

fn message(r: Result<Prepared, AppError>) -> String {
    match r {
        Err(AppError::Validation(m)) => m,
        other => panic!("expected a validation error, got {other:?}"),
    }
}

#[test]
fn accepts_any_method_token_and_absolute_urls() {
    let p = validate(&req("PROPFIND", "https://h.test/a?b=1", &[])).unwrap();
    assert_eq!(p.method.as_str(), "PROPFIND");
    assert_eq!(p.url.as_str(), "https://h.test/a?b=1");
    assert!(message(validate(&req("BAD METHOD", "https://h.test/", &[]))).contains("method"));
    assert!(message(validate(&req("GET", "/relative", &[]))).contains("absolute"));
    assert!(message(validate(&req("GET", "ftp://h.test/", &[]))).contains("absolute"));
}

#[test]
fn drops_managed_headers_and_a_redundant_host() {
    let p = validate(&req(
        "GET",
        "https://h.test:8443/",
        &[
            ("Host", "h.test:8443"),
            ("Content-Length", "3"),
            ("Accept-Encoding", "gzip"),
            ("Connection", "keep-alive"),
            ("Cookie", "a=1"),
            ("X-Two", "1"),
            ("x-two", "2"),
        ],
    ))
    .unwrap();
    let names: Vec<&str> = p.headers.keys().map(|k| k.as_str()).collect();
    assert_eq!(names, vec!["cookie", "x-two", "user-agent"]);
    assert_eq!(p.headers.get_all("x-two").iter().count(), 2);
    assert_eq!(p.headers["user-agent"], DEFAULT_USER_AGENT);

    // A Host that differs from the URL is kept; a given User-Agent wins.
    let p = validate(&req(
        "GET",
        "https://h.test/",
        &[("Host", "internal.test"), ("User-Agent", "Mozilla")],
    ))
    .unwrap();
    assert_eq!(p.headers["host"], "internal.test");
    assert_eq!(p.headers["user-agent"], "Mozilla");
}

#[test]
fn rejects_invalid_headers_and_huge_bodies() {
    assert!(message(validate(&req(
        "GET",
        "https://h.test/",
        &[("bad name", "x")]
    )))
    .contains("header name"));
    assert!(message(validate(&req("GET", "https://h.test/", &[("X", "a\nb")]))).contains("value"));
    let mut r = req("POST", "https://h.test/", &[]);
    r.body = Some("x".repeat(MAX_BODY + 1));
    assert!(message(validate(&r)).contains("4 MiB"));
}

#[test]
fn authority_leaves_out_default_ports() {
    assert_eq!(
        authority(&Url::parse("https://h.test:443/").unwrap()),
        "h.test"
    );
    assert_eq!(
        authority(&Url::parse("http://h.test:8080/").unwrap()),
        "h.test:8080"
    );
}
