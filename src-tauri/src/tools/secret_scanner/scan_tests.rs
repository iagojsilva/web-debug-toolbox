//! Unit tests for `scan.rs` (the pure detection logic).
//!
//! Project rule: tests live in their own `<file>_tests.rs` file, never inline. See CLAUDE.md.

use super::*;

fn rules(line: &str) -> Vec<String> {
    detect_line(line).into_iter().map(|m| m.rule).collect()
}

#[test]
fn entropy_is_higher_for_random_than_repeated() {
    assert!(shannon_entropy("aaaaaaaa") < 1.0);
    assert!(shannon_entropy("Tr0ub4dor&3xKpq9fLmz") > 3.5);
    assert_eq!(shannon_entropy(""), 0.0);
}

#[test]
fn is_hex_only_for_hex_digits() {
    assert!(is_hex("deadBEEF0123"));
    assert!(!is_hex("deadbeefg"));
    assert!(!is_hex(""));
}

#[test]
fn tokens_splits_on_non_token_chars() {
    let t = tokens("key = \"ab-cd_ef.gh\"; other");
    let got: Vec<&str> = t.iter().map(|(_, s)| *s).collect();
    assert_eq!(got, vec!["key", "ab-cd_ef.gh", "other"]);
    // Offsets point at the token start.
    assert_eq!(t[1].0, 7);
}

#[test]
fn known_formats_are_recognized() {
    assert_eq!(known_format("AKIAJVZ4X7QK2L3M9PQR"), Some("AWS Access Key ID"));
    assert_eq!(
        known_format("ghp_abcdefghijklmnopqrstuvwxyz0123456789"),
        Some("GitHub Token")
    );
    assert_eq!(
        known_format("sk_live_51HxYzAbCdEfGhIjKlMnOpQr"),
        Some("Stripe Secret Key")
    );
    assert_eq!(
        known_format("xoxb-123456789012-abcdefABCDEF"),
        Some("Slack Token")
    );
    assert_eq!(
        known_format("AIzaSyC7eN7cJU7OYYbdva8VlBF3uPikqe8xR_A"),
        Some("Google API Key")
    );
    let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N";
    assert_eq!(known_format(jwt), Some("JSON Web Token (JWT)"));
    assert_eq!(known_format("just-a-normal-word"), None);
}

#[test]
fn aws_example_key_is_treated_as_placeholder() {
    assert!(is_placeholder("AKIAIOSFODNN7EXAMPLE"));
    // So it is not reported even though it matches the AWS format.
    assert!(rules("aws_key = AKIAIOSFODNN7EXAMPLE").is_empty());
}

#[test]
fn placeholders_and_templates_are_ignored() {
    assert!(is_placeholder("your-api-key-here"));
    assert!(is_placeholder("changeme"));
    assert!(is_placeholder("${SECRET_TOKEN}"));
    assert!(is_placeholder("xxxxxxxxxxxx"));
    assert!(!is_placeholder("AKIAJVZ4X7QK2L3M9PQR"));
}

#[test]
fn known_format_match_is_high_confidence_without_a_keyword() {
    let m = detect_line("const x = \"AKIAJVZ4X7QK2L3M9PQR\";");
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].rule, "AWS Access Key ID");
    assert_eq!(m[0].confidence, Confidence::High);
}

#[test]
fn generic_secret_needs_a_keyword_nearby() {
    let token = "aZ3kP9qW7xR2mN8vB5cD1fG4hJ6lS0tY";
    // No keyword: not flagged (avoids tagging random ids/hashes).
    assert!(detect_line(&format!("value = \"{token}\"")).is_empty());
    // With a keyword: flagged as medium confidence.
    let m = detect_line(&format!("api_key = \"{token}\""));
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].confidence, Confidence::Medium);
    assert!(m[0].rule.contains("api_key"));
}

#[test]
fn pem_private_key_header_is_detected() {
    let r = rules("-----BEGIN RSA PRIVATE KEY-----");
    assert_eq!(r, vec!["Private Key (PEM)".to_string()]);
    assert!(rules("-----BEGIN PUBLIC KEY-----").is_empty());
}

#[test]
fn mask_never_reveals_the_whole_token() {
    assert_eq!(mask("AKIAJVZ4X7QK2L3M9PQR"), "AKIA…9PQR");
    assert_eq!(mask("short1"), "s…");
    let masked = mask("abcdefghij");
    assert!(masked.contains('…'));
    assert!(masked.len() < "abcdefghij".len() + "…".len());
}

#[test]
fn skipped_paths_cover_noise_sources() {
    assert!(should_skip_path("node_modules/pkg/index.js"));
    assert!(should_skip_path("a/b/.git/config"));
    assert!(should_skip_path("dist/app.js"));
    assert!(should_skip_path("pnpm-lock.yaml"));
    assert!(should_skip_path("src/foo.spec.ts"));
    assert!(should_skip_path("tests/fixtures/data.json"));
    assert!(should_skip_path("assets/logo.png"));
    assert!(should_skip_path("bundle.min.js"));
    assert!(!should_skip_path("src/config.ts"));
    assert!(!should_skip_path(".env"));
}

#[test]
fn binary_content_is_detected_by_nul_byte() {
    assert!(looks_binary(b"\x7fELF\x00\x01"));
    assert!(!looks_binary(b"plain text config"));
}

#[test]
fn certificate_files_are_classified_by_name() {
    assert_eq!(classify_cert_file("cacert.pem"), Some(("Certificate file", Confidence::Low)));
    assert_eq!(classify_cert_file("RapidSSL.cer"), Some(("Certificate file", Confidence::Low)));
    assert_eq!(classify_cert_file("trustedcas.bks"), Some(("Keystore / key file", Confidence::Medium)));
    assert_eq!(classify_cert_file("server.p12"), Some(("Keystore / key file", Confidence::Medium)));
    // Extensionless but clearly certificate material by name.
    assert_eq!(classify_cert_file("cacert_pem"), Some(("Certificate file", Confidence::Low)));
    assert_eq!(classify_cert_file("debug_cert_piwik_desenv"), Some(("Certificate file", Confidence::Low)));
    assert_eq!(classify_cert_file("main.kt"), None);
}

#[test]
fn pem_certificate_block_is_detected_in_content() {
    assert!(pem_cert_marker("-----BEGIN CERTIFICATE-----\nMIIF...\n"));
    assert!(pem_cert_marker("-----BEGIN PUBLIC KEY-----"));
    assert!(!pem_cert_marker("just some config text"));
}

#[test]
fn custom_deep_link_schemes_are_found() {
    let line = r#"<data android:scheme="bbapp" android:host="pay"/>"#;
    let got = deep_link_schemes(line);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].1, "bbapp");
    // Standard schemes are ignored.
    assert!(deep_link_schemes(r#"<data android:scheme="https"/>"#).is_empty());
    // Resource-referenced schemes are kept (still a deep-link entry point).
    assert_eq!(
        deep_link_schemes(r#"<data android:scheme="@string/evergage_scheme"/>"#)[0].1,
        "@string/evergage_scheme"
    );
}

#[test]
fn deep_link_scheme_surfaces_through_detect_line() {
    let m = detect_line(r#"<data android:scheme="bbvc"/>"#);
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].category, Category::DeepLink);
    assert_eq!(m[0].confidence, Confidence::Low);
    assert_eq!(m[0].token, "bbvc");
}
