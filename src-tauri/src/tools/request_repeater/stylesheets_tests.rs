//! Unit tests for `stylesheets.rs`.
//!
//! Project rule: tests live in their own `<file>_tests.rs` file, never inline. See CLAUDE.md.

use super::*;

fn req(urls: &[&str]) -> StylesheetRequest {
    StylesheetRequest {
        urls: urls.iter().map(|u| u.to_string()).collect(),
        headers: vec![],
        accept_invalid_certs: false,
    }
}

#[test]
fn validate_accepts_http_and_https() {
    let urls = validate(&req(&["http://a.test/x.css", "https://b.test/y.css"])).unwrap();
    assert_eq!(urls.len(), 2);
}

#[test]
fn validate_rejects_other_schemes_and_relative_urls() {
    assert!(validate(&req(&["ftp://a.test/x.css"])).is_err());
    assert!(validate(&req(&["/x.css"])).is_err());
    assert!(validate(&req(&["data:text/css,a{}"])).is_err());
}

#[test]
fn validate_limits_the_count() {
    let many: Vec<String> = (0..=MAX_STYLESHEETS)
        .map(|i| format!("http://a.test/{i}.css"))
        .collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    assert!(validate(&req(&many)).is_err());
    assert!(validate(&req(&many[..MAX_STYLESHEETS])).is_ok());
}

#[test]
fn finds_import_forms() {
    let css = r#"@import "a.css";
@import url(b.css) screen and (min-width: 600px);
@IMPORT url( 'c.css' );
@import url("d.css") layer(base);
body { color: red }"#;
    let found = find_imports(css);
    let hrefs: Vec<&str> = found.iter().map(|r| r.href.as_str()).collect();
    assert_eq!(hrefs, ["a.css", "b.css", "c.css", "d.css"]);
    assert_eq!(found[0].condition, "");
    assert_eq!(found[1].condition, "screen and (min-width: 600px)");
    assert_eq!(found[3].condition, "layer(base)");
    assert_eq!(&css[found[0].start..found[0].end], r#"@import "a.css";"#);
}

#[test]
fn ignores_imports_in_comments_and_strings() {
    let css =
        r#"/* @import "no.css"; */ a::before { content: "@import 'no2.css';" } @importx "no3";"#;
    assert!(find_imports(css).is_empty());
}

#[test]
fn import_without_semicolon_runs_to_the_end() {
    let found = find_imports(r#"@import "a.css""#);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].href, "a.css");
}

#[test]
fn wraps_media_conditions_only() {
    assert_eq!(wrap_condition("a{}", ""), "a{}");
    assert_eq!(wrap_condition("a{}", "print"), "@media print {\na{}\n}");
    assert_eq!(wrap_condition("a{}", "layer(x)"), "a{}");
    assert_eq!(wrap_condition("a{}", "supports(display: grid)"), "a{}");
}

#[test]
fn header_list_skips_invalid_headers() {
    let headers = vec![
        HeaderPair {
            name: "Cookie".into(),
            value: "a=1".into(),
        },
        HeaderPair {
            name: "bad name".into(),
            value: "x".into(),
        },
        HeaderPair {
            name: "X-Bad-Value".into(),
            value: "a\nb".into(),
        },
    ];
    let list = header_list(&headers);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].0.as_str(), "cookie");
}
