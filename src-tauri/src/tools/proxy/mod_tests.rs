use super::*;
use crate::app_core::settings::ProxySettings;

fn upstream(enabled: bool, url: &str) -> AppSettings {
    AppSettings {
        proxy: ProxySettings {
            enabled,
            url: url.into(),
        },
    }
}

#[test]
fn rejects_an_app_wide_proxy_pointing_at_itself() {
    assert!(check_no_loop(&upstream(true, "http://127.0.0.1:8888"), 8888).is_err());
    assert!(check_no_loop(&upstream(true, "http://localhost:8888/"), 8888).is_err());
    assert!(check_no_loop(&upstream(true, "http://[::1]:8888"), 8888).is_err());
}

#[test]
fn allows_other_upstream_proxies() {
    assert!(check_no_loop(&upstream(true, "http://127.0.0.1:8080"), 8888).is_ok());
    assert!(check_no_loop(&upstream(true, "http://10.0.0.2:8888"), 8888).is_ok());
    assert!(check_no_loop(&upstream(false, "http://127.0.0.1:8888"), 8888).is_ok());
    assert!(check_no_loop(&upstream(true, "http://127.0.0.1:80"), 0).is_ok());
}

#[test]
fn status_reports_the_ca_once_created() {
    let dir = tempfile::tempdir().unwrap();
    let state = ProxyState::new(dir.path().to_path_buf());
    assert_eq!(
        state.status(),
        ProxyStatus {
            running: false,
            port: None,
            ca_cert_path: None
        }
    );
    state.ca().unwrap();
    let path = state.status().ca_cert_path.unwrap();
    assert!(path.ends_with(ca::CA_CERT_FILE));
}

#[test]
fn config_defaults() {
    let c: ProxyConfig = serde_json::from_str("{}").unwrap();
    assert_eq!(c, ProxyConfig::default());
    assert_eq!(c.port, models::DEFAULT_PORT);
    assert!(!c.accept_invalid_certs);
    let c: ProxyConfig =
        serde_json::from_str(r#"{"port":9000,"acceptInvalidCerts":true}"#).unwrap();
    assert_eq!((c.port, c.accept_invalid_certs), (9000, true));
    assert!(c.scope.is_empty());
}

#[test]
fn events_serialize_with_a_type_tag() {
    let e = ProxyEvent::Failed {
        id: 3,
        error: "boom".into(),
        duration_ms: 5,
        response: None,
    };
    let v = serde_json::to_value(e).unwrap();
    assert_eq!(v["type"], "failed");
    assert_eq!(v["durationMs"], 5);
}

#[test]
fn scope_is_shared_with_the_running_proxy() {
    let dir = tempfile::tempdir().unwrap();
    let state = ProxyState::new(dir.path().to_path_buf());
    let shared = Arc::clone(&state.scope);
    state.set_scope(vec!["a.test".into()]);
    assert_eq!(*shared.read().unwrap(), vec!["a.test".to_string()]);
    let c: ProxyConfig = serde_json::from_str(r#"{"scope":["x.test"]}"#).unwrap();
    assert_eq!(c.scope, vec!["x.test"]);
}
