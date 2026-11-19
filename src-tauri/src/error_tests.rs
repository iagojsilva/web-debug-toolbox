//! Unit tests for `error.rs`.
//!
//! Project rule: tests live in their own `<file>_tests.rs` file, never inline. See CLAUDE.md.

use super::*;

#[test]
fn serializes_with_kind_and_message() {
    let json = serde_json::to_value(AppError::Validation("bad".into())).unwrap();
    assert_eq!(
        json,
        serde_json::json!({ "kind": "validation", "message": "bad" })
    );
    let json = serde_json::to_value(AppError::Io("disk".into())).unwrap();
    assert_eq!(json, serde_json::json!({ "kind": "io", "message": "disk" }));
    let json = serde_json::to_value(AppError::Http("net".into())).unwrap();
    assert_eq!(
        json,
        serde_json::json!({ "kind": "http", "message": "net" })
    );
    let json = serde_json::to_value(AppError::Internal("oops".into())).unwrap();
    assert_eq!(
        json,
        serde_json::json!({ "kind": "internal", "message": "oops" })
    );
}

#[test]
fn display_is_the_message() {
    assert_eq!(AppError::Validation("x".into()).to_string(), "x");
}
