//! Unit tests for `mod.rs`.
//!
//! Project rule: tests live in their own `<file>_tests.rs` file, never inline. See CLAUDE.md.

use super::*;

#[test]
fn clear_only_matching_run() {
    let state = RepeaterState::default();
    *lock(&state.0) = Some(("a".to_string(), CancellationToken::new()));
    clear_if_current(&state.0, "b");
    assert!(lock(&state.0).is_some());
    clear_if_current(&state.0, "a");
    assert!(lock(&state.0).is_none());
}
