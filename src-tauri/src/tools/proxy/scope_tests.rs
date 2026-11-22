use super::*;

#[test]
fn normalizes_hosts_urls_and_ports() {
    let n = |s: &str| normalize_pattern(s).unwrap();
    assert_eq!(n(" Example.COM "), "example.com");
    assert_eq!(n("https://api.example.com/v1/login?x=1"), "api.example.com");
    assert_eq!(n("example.com:8443"), "example.com");
    assert_eq!(n("*.example.com"), "*.example.com");
    assert_eq!(n("[::1]:8080"), "[::1]");
    assert_eq!(n("127.0.0.1"), "127.0.0.1");
}

#[test]
fn rejects_empty_or_odd_patterns() {
    for bad in ["", "   ", "*", "*.*", "exa mple.com", "https://", "a b/c"] {
        assert!(normalize_pattern(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn scope_lists_are_deduplicated_and_capped() {
    let raw = vec!["a.com".to_string(), "A.com".into(), "https://b.com/".into()];
    assert_eq!(normalize_scope(&raw).unwrap(), vec!["a.com", "b.com"]);
    let many: Vec<String> = (0..=MAX_PATTERNS).map(|i| format!("h{i}.com")).collect();
    assert!(normalize_scope(&many).is_err());
}

#[test]
fn glob_matching() {
    assert!(host_matches("example.com", "example.com"));
    assert!(host_matches("example.com", "EXAMPLE.com"));
    assert!(!host_matches("example.com", "api.example.com"));
    assert!(!host_matches("example.com", "example.com.evil.net"));
    assert!(host_matches("*.example.com", "api.example.com"));
    assert!(host_matches("*.example.com", "a.b.example.com"));
    assert!(!host_matches("*.example.com", "example.com"));
    assert!(host_matches("example.*", "example.org"));
    assert!(host_matches("api*.test", "api-v2.test"));
    assert!(host_matches("*a*b*", "xxaxxbxx"));
    assert!(!host_matches("*a*b", "xxaxxbxxc"));
    assert!(host_matches("127.0.0.*", "127.0.0.1"));
}

#[test]
fn empty_scope_records_everything() {
    assert!(in_scope(&[], "anything.test"));
    let scope = vec!["a.test".to_string(), "*.b.test".into()];
    assert!(in_scope(&scope, "a.test"));
    assert!(in_scope(&scope, "x.b.test"));
    assert!(!in_scope(&scope, "c.test"));
}
