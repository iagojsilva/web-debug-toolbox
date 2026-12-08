//! Unit tests for `mod.rs` (the filesystem walk and `run_scan`, the synchronous scan core).
//!
//! Project rule: tests live in their own `<file>_tests.rs` file, never inline. See CLAUDE.md.

use super::*;
use std::fs;

fn write(dir: &Path, rel: &str, contents: &[u8]) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, contents).unwrap();
}

#[test]
fn scan_finds_real_keys_and_skips_noise() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();

    write(root, ".env", b"AWS_ACCESS_KEY_ID=AKIAJVZ4X7QK2L3M9PQR\n");
    write(
        root,
        "src/config.ts",
        b"export const githubToken = 'ghp_abcdefghijklmnopqrstuvwxyz0123456789';\n",
    );
    // Placeholder: must NOT be reported.
    write(root, "src/example.ts", b"const key = 'your-api-key-here';\n");
    // Skipped by path: a matching key here must not surface.
    write(
        root,
        "node_modules/pkg/index.js",
        b"const k = 'AKIAJVZ4X7QK2L3M9PQR';\n",
    );
    // Binary file: skipped.
    write(root, "assets/blob.bin", b"\x00\x01\x02AKIAJVZ4X7QK2L3M9PQR");

    let res = run_scan(&root.display().to_string()).unwrap();

    let rules: Vec<(&str, &str)> = res
        .findings
        .iter()
        .map(|f| (f.file.as_str(), f.rule.as_str()))
        .collect();
    assert!(rules.contains(&(".env", "AWS Access Key ID")), "got {rules:?}");
    assert!(rules.contains(&("src/config.ts", "GitHub Token")), "got {rules:?}");
    // No finding came from node_modules or the placeholder file.
    assert!(res.findings.iter().all(|f| !f.file.contains("node_modules")));
    assert!(res.findings.iter().all(|f| f.file != "src/example.ts"));
    // The AWS preview is masked.
    let aws = res.findings.iter().find(|f| f.rule == "AWS Access Key ID").unwrap();
    assert_eq!(aws.preview, "AKIA…9PQR");
    assert_eq!(aws.length, 20);
    assert_eq!(aws.line, 1);
    assert!(!res.truncated);
    assert!(res.files_scanned >= 3);
}

#[test]
fn high_confidence_findings_sort_first() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    // One medium (entropy near keyword) and one high (known format).
    write(
        root,
        "a.txt",
        b"password = \"aZ3kP9qW7xR2mN8vB5cD1fG4hJ6lS0tY\"\n",
    );
    write(root, "b.txt", b"AKIAJVZ4X7QK2L3M9PQR\n");

    let res = run_scan(&root.display().to_string()).unwrap();
    assert_eq!(res.findings.len(), 2, "got {:?}", res.findings);
    assert_eq!(res.findings[0].confidence, models::Confidence::High);
    assert_eq!(res.findings[1].confidence, models::Confidence::Medium);
}

#[test]
fn finds_certificate_files_and_deep_links() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();

    // A binary keystore (NUL byte) — flagged by name even though its content is not scanned.
    write(root, "assets/trustedcas.bks", b"\x00BKS\x01binary-keystore-bytes");
    // An extensionless PEM certificate file — flagged by content.
    write(
        root,
        "res/raw/cacert_pem",
        b"-----BEGIN CERTIFICATE-----\nMIIFakeb64==\n-----END CERTIFICATE-----\n",
    );
    // A manifest with a custom deep-link scheme repeated across two components.
    write(
        root,
        "AndroidManifest.xml",
        br#"<activity android:name=".A"><intent-filter><data android:scheme="bbapp"/></intent-filter></activity>
<activity android:name=".B"><intent-filter><data android:scheme="bbapp"/><data android:scheme="https"/></intent-filter></activity>"#,
    );

    let res = run_scan(&root.display().to_string()).unwrap();

    let certs: Vec<&str> = res
        .findings
        .iter()
        .filter(|f| f.category == models::Category::Certificate)
        .map(|f| f.file.as_str())
        .collect();
    assert!(certs.contains(&"assets/trustedcas.bks"), "got {certs:?}");
    assert!(certs.contains(&"res/raw/cacert_pem"), "got {certs:?}");

    let deep_links: Vec<&str> = res
        .findings
        .iter()
        .filter(|f| f.category == models::Category::DeepLink)
        .map(|f| f.preview.as_str())
        .collect();
    // The custom scheme is reported once (deduped), the standard https scheme not at all.
    assert_eq!(deep_links, vec!["bbapp"], "got {deep_links:?}");
}

#[test]
fn empty_path_is_a_validation_error() {
    let err = run_scan("   ").unwrap_err();
    assert!(matches!(err, AppError::Validation(_)));
}

#[test]
fn missing_folder_is_a_validation_error() {
    let err = run_scan("/no/such/folder/here/42").unwrap_err();
    assert!(matches!(err, AppError::Validation(_)));
}
