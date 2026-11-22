use super::*;

fn map(pairs: &[(&str, &str)]) -> HeaderMap {
    let mut m = HeaderMap::new();
    for (n, v) in pairs {
        m.append(
            HeaderName::from_bytes(n.as_bytes()).unwrap(),
            HeaderValue::from_str(v).unwrap(),
        );
    }
    m
}

#[test]
fn hop_by_hop_headers_are_not_forwarded() {
    let h = map(&[
        ("host", "example.com"),
        ("connection", "keep-alive, X-Secret"),
        ("x-secret", "1"),
        ("proxy-connection", "keep-alive"),
        ("proxy-authorization", "Basic x"),
        ("transfer-encoding", "chunked"),
        ("accept", "*/*"),
        ("cookie", "a=1"),
        ("cookie", "b=2"),
    ]);
    let req = forwardable_headers(&h, true);
    let names: Vec<&str> = req.keys().map(|k| k.as_str()).collect();
    assert_eq!(names, vec!["accept", "cookie"]);
    assert_eq!(req.get_all("cookie").iter().count(), 2);

    // Responses keep Host-like headers but drop hop-by-hop ones.
    let resp = forwardable_headers(&map(&[("host", "x"), ("keep-alive", "timeout=5")]), false);
    assert!(resp.contains_key("host"));
    assert!(!resp.contains_key("keep-alive"));
}

#[test]
fn header_pairs_keep_order_and_duplicates() {
    let pairs = header_pairs(&map(&[("a", "1"), ("b", "2"), ("a", "3")]));
    let flat: Vec<(String, String)> = pairs.into_iter().map(|p| (p.name, p.value)).collect();
    assert_eq!(
        flat,
        vec![
            ("a".into(), "1".into()),
            ("a".into(), "3".into()),
            ("b".into(), "2".into())
        ]
    );
}

#[test]
fn recognises_requests_to_the_proxy_itself() {
    let a = |s: &str| s.parse::<Authority>().unwrap();
    assert!(is_self(&a("wdt.proxy"), 8888));
    assert!(is_self(&a("WDT.PROXY:80"), 8888));
    assert!(is_self(&a("127.0.0.1:8888"), 8888));
    assert!(is_self(&a("localhost:8888"), 8888));
    assert!(is_self(&a("[::1]:8888"), 8888));
    assert!(!is_self(&a("127.0.0.1:3000"), 8888));
    assert!(!is_self(&a("example.com:8888"), 8888));
}

#[tokio::test]
async fn prefixed_replays_the_sniffed_bytes() {
    let (mut client, server) = tokio::io::duplex(64);
    tokio::io::AsyncWriteExt::write_all(&mut client, b"llo")
        .await
        .unwrap();
    drop(client);
    let mut io = Prefixed::new(b"he".to_vec(), server);
    let mut out = String::new();
    io.read_to_string(&mut out).await.unwrap();
    assert_eq!(out, "hello");
}
