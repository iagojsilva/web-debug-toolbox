//! Integration tests for the intercepting proxy: real sockets, a wiremock upstream for HTTP and
//! a local TLS server for HTTPS interception.

use std::convert::Infallible;
use std::io::Write;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use bytes::Bytes;
use http_body_util::Full;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use web_debug_toolbox_lib::app_core::settings::AppSettings;
use web_debug_toolbox_lib::tools::proxy::ca::CertAuthority;
use web_debug_toolbox_lib::tools::proxy::models::{ProxyConfig, ProxyEvent};
use web_debug_toolbox_lib::tools::proxy::server::{serve, ProxyContext};
use web_debug_toolbox_lib::tools::proxy::upstream_client;
use wiremock::matchers::{body_string, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

struct Proxy {
    port: u16,
    events: mpsc::UnboundedReceiver<ProxyEvent>,
    token: CancellationToken,
    ca: Arc<CertAuthority>,
    scope: Arc<RwLock<Vec<String>>>,
    _dir: tempfile::TempDir,
}

async fn start_proxy(accept_invalid_certs: bool) -> Proxy {
    start_scoped_proxy(accept_invalid_certs, Vec::new()).await
}

async fn start_scoped_proxy(accept_invalid_certs: bool, scope: Vec<String>) -> Proxy {
    let dir = tempfile::tempdir().unwrap();
    let ca = Arc::new(CertAuthority::load_or_create(dir.path()).unwrap());
    let config = ProxyConfig {
        port: 0,
        accept_invalid_certs,
        scope: Vec::new(),
    };
    let client = upstream_client(&config, &AppSettings::default()).unwrap();
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, events) = mpsc::unbounded_channel();
    let sink = Arc::new(move |e: ProxyEvent| {
        let _ = tx.send(e);
    });
    let token = CancellationToken::new();
    let scope = Arc::new(RwLock::new(scope));
    let ctx = Arc::new(ProxyContext::new(
        client,
        Arc::clone(&ca),
        sink,
        port,
        Arc::clone(&scope),
    ));
    tokio::spawn(serve(listener, ctx, token.clone()));
    Proxy {
        port,
        events,
        token,
        ca,
        scope,
        _dir: dir,
    }
}

/// A "browser": goes through the proxy and trusts only the proxy's CA for HTTPS.
fn browser(p: &Proxy) -> reqwest::Client {
    let ca = reqwest::Certificate::from_pem(p.ca.cert_pem().as_bytes()).unwrap();
    reqwest::Client::builder()
        .proxy(reqwest::Proxy::all(format!("http://127.0.0.1:{}", p.port)).unwrap())
        .tls_built_in_root_certs(false)
        .add_root_certificate(ca)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .unwrap()
}

async fn next_event(p: &mut Proxy) -> ProxyEvent {
    tokio::time::timeout(Duration::from_secs(5), p.events.recv())
        .await
        .expect("timed out waiting for a proxy event")
        .expect("event channel closed")
}

#[tokio::test]
async fn records_a_plain_http_exchange() {
    let upstream = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/hello"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/plain")
                .insert_header("x-upstream", "yes")
                .set_body_string("hi there"),
        )
        .expect(1)
        .mount(&upstream)
        .await;
    let mut p = start_proxy(false).await;

    let resp = browser(&p)
        .get(format!("{}/hello?a=1", upstream.uri()))
        .header("x-from-browser", "1")
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.headers()["x-upstream"], "yes");
    assert_eq!(resp.text().await.unwrap(), "hi there");

    let ProxyEvent::Request { request } = next_event(&mut p).await else {
        panic!("expected a request event")
    };
    assert_eq!(request.id, 1);
    assert_eq!(request.method, "GET");
    assert_eq!(request.url, format!("{}/hello?a=1", upstream.uri()));
    assert!(request.headers.iter().any(|h| h.name == "x-from-browser"));
    assert_eq!(request.body.size_bytes, 0);

    let ProxyEvent::Response { id, response } = next_event(&mut p).await else {
        panic!("expected a response event")
    };
    assert_eq!(id, 1);
    assert_eq!(response.status, 200);
    assert_eq!(response.body.text.as_deref(), Some("hi there"));
    assert_eq!(response.body.size_bytes, 8);
    assert!(response.headers.iter().any(|h| h.name == "x-upstream"));
}

#[tokio::test]
async fn forwards_and_records_request_bodies() {
    let upstream = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/login"))
        .and(body_string("user=admin&pass=x"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", "/home"))
        .expect(1)
        .mount(&upstream)
        .await;
    let mut p = start_proxy(false).await;

    let resp = browser(&p)
        .post(format!("{}/login", upstream.uri()))
        .header("content-type", "application/x-www-form-urlencoded")
        .body("user=admin&pass=x")
        .send()
        .await
        .unwrap();
    // Redirects are passed to the browser, not followed by the proxy.
    assert_eq!(resp.status(), 302);

    let ProxyEvent::Request { request } = next_event(&mut p).await else {
        panic!("expected a request event")
    };
    assert_eq!(request.method, "POST");
    assert_eq!(request.body.text.as_deref(), Some("user=admin&pass=x"));
    let ProxyEvent::Response { response, .. } = next_event(&mut p).await else {
        panic!("expected a response event")
    };
    assert_eq!(response.status, 302);
}

#[tokio::test]
async fn compressed_responses_are_forwarded_as_is_and_decoded_for_display() {
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(br#"{"ok":true}"#).unwrap();
    let compressed = gz.finish().unwrap();
    let upstream = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-encoding", "gzip")
                .insert_header("content-type", "application/json")
                .set_body_bytes(compressed.clone()),
        )
        .mount(&upstream)
        .await;
    let mut p = start_proxy(false).await;

    // This client decompresses itself (gzip feature), like a browser.
    let text = browser(&p)
        .get(format!("{}/data", upstream.uri()))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(text, r#"{"ok":true}"#);

    next_event(&mut p).await;
    let ProxyEvent::Response { response, .. } = next_event(&mut p).await else {
        panic!("expected a response event")
    };
    assert_eq!(response.body.size_bytes, compressed.len() as u64);
    assert_eq!(response.body.decoded_from.as_deref(), Some("gzip"));
    assert_eq!(response.body.text.as_deref(), Some(r#"{"ok":true}"#));
}

#[tokio::test]
async fn unreachable_upstream_gives_502_and_a_failed_event() {
    // A port that was free a moment ago.
    let port = TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut p = start_proxy(false).await;
    let resp = browser(&p)
        .get(format!("http://127.0.0.1:{port}/x"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 502);
    assert!(resp.text().await.unwrap().contains("could not reach"));

    next_event(&mut p).await;
    let ProxyEvent::Failed {
        error, response, ..
    } = next_event(&mut p).await
    else {
        panic!("expected a failed event")
    };
    assert!(error.contains("could not reach"), "{error}");
    assert!(response.is_none());
}

#[tokio::test]
async fn serves_its_own_page_and_the_ca_certificate() {
    let mut p = start_proxy(false).await;
    let client = browser(&p);
    let pem = client
        .get("http://wdt.proxy/ca.crt")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(pem, p.ca.cert_pem());

    let page = client
        .get("http://wdt.proxy/")
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(page.contains("Web Debug Toolbox proxy"));

    // Not part of the history.
    assert!(p.events.try_recv().is_err());
}

/// An HTTPS server on 127.0.0.1 with a certificate for "localhost" from its own CA (untrusted
/// by the proxy, which therefore needs `accept_invalid_certs`).
async fn https_upstream() -> u16 {
    let dir = tempfile::tempdir().unwrap();
    let other_ca = CertAuthority::load_or_create(dir.path()).unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(other_ca.server_config("localhost").unwrap());
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let _dir = dir;
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                return;
            };
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let Ok(tls) = acceptor.accept(stream).await else {
                    return;
                };
                let svc = service_fn(|req: Request<hyper::body::Incoming>| async move {
                    let body = format!("secret for {}", req.uri().path());
                    Ok::<_, Infallible>(Response::new(Full::new(Bytes::from(body))))
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(TokioIo::new(tls), svc)
                    .await;
            });
        }
    });
    port
}

#[tokio::test]
async fn intercepts_https_with_its_own_ca() {
    let upstream_port = https_upstream().await;
    let mut p = start_proxy(true).await;

    let url = format!("https://localhost:{upstream_port}/account?id=7");
    let resp = browser(&p).get(&url).send().await.unwrap();
    assert_eq!(resp.status(), 200);
    assert_eq!(resp.text().await.unwrap(), "secret for /account");

    let ProxyEvent::Request { request } = next_event(&mut p).await else {
        panic!("expected a request event")
    };
    assert_eq!(request.url, url);
    let ProxyEvent::Response { response, .. } = next_event(&mut p).await else {
        panic!("expected a response event")
    };
    assert_eq!(response.body.text.as_deref(), Some("secret for /account"));
}

#[tokio::test]
async fn https_upstream_with_an_invalid_certificate_fails_unless_accepted() {
    let upstream_port = https_upstream().await;
    let mut p = start_proxy(false).await;
    let resp = browser(&p)
        .get(format!("https://localhost:{upstream_port}/"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 502);
    next_event(&mut p).await;
    assert!(matches!(
        next_event(&mut p).await,
        ProxyEvent::Failed { .. }
    ));
}

#[tokio::test]
async fn only_in_scope_hosts_are_recorded_but_everything_is_forwarded() {
    let upstream = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string("ok"))
        .expect(3)
        .mount(&upstream)
        .await;
    let port = upstream.address().port();
    let mut p = start_scoped_proxy(false, vec!["localhost".into()]).await;
    let client = browser(&p);

    // 127.0.0.1 is out of scope: forwarded, not recorded.
    let out = client
        .get(format!("http://127.0.0.1:{port}/out"))
        .send()
        .await
        .unwrap();
    assert_eq!(out.text().await.unwrap(), "ok");
    // localhost is in scope.
    client
        .get(format!("http://localhost:{port}/in"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let ProxyEvent::Request { request } = next_event(&mut p).await else {
        panic!("expected a request event")
    };
    assert_eq!(request.url, format!("http://localhost:{port}/in"));
    assert_eq!(request.id, 1);
    assert!(matches!(
        next_event(&mut p).await,
        ProxyEvent::Response { id: 1, .. }
    ));

    // Scope changes apply to the running proxy.
    *p.scope.write().unwrap() = vec!["127.0.0.*".into()];
    client
        .get(format!("http://127.0.0.1:{port}/now-in"))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let ProxyEvent::Request { request } = next_event(&mut p).await else {
        panic!("expected a request event")
    };
    assert!(request.url.ends_with("/now-in"));
    next_event(&mut p).await;
    assert!(p.events.try_recv().is_err());
}

#[tokio::test]
async fn stops_listening_when_cancelled() {
    let p = start_proxy(false).await;
    p.token.cancel();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let refused = tokio::net::TcpStream::connect(("127.0.0.1", p.port)).await;
    assert!(refused.is_err());
}

#[tokio::test]
async fn stopping_closes_open_https_tunnels() {
    let upstream_port = https_upstream().await;
    let mut p = start_proxy(true).await;
    // One client: the second request would reuse the kept-alive CONNECT tunnel.
    let client = browser(&p);
    let url = format!("https://localhost:{upstream_port}/account");
    assert_eq!(client.get(&url).send().await.unwrap().status(), 200);
    next_event(&mut p).await;
    next_event(&mut p).await;

    p.token.cancel();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let second = client.get(&url).send().await;
    assert!(second.is_err(), "{second:?}");
    assert!(p.events.try_recv().is_err());
}

/// Real Chrome through the proxy to a real HTTPS site, trusting the CA only through the launch
/// flags used by "Open browser". Needs Chrome/Chromium and internet access:
/// `cargo test --test proxy real_chrome -- --ignored`
#[tokio::test]
#[ignore = "needs a Chromium-based browser and internet access"]
async fn real_chrome_goes_through_the_proxy() {
    use web_debug_toolbox_lib::tools::proxy::browser::{browser_args, find_browser};
    let mut p = start_proxy(false).await;
    let chrome = find_browser(std::env::var_os("PATH")).expect("no Chromium-based browser");
    let profile = tempfile::tempdir().unwrap();
    let mut args = browser_args(p.port, &p.ca.spki_sha256_base64(), profile.path());
    args.pop(); // start page
    args.extend([
        "--headless=new".into(),
        "--disable-gpu".into(),
        "--dump-dom".into(),
        "https://example.com/".into(),
    ]);
    let out = tokio::process::Command::new(chrome)
        .args(&args)
        .output()
        .await
        .unwrap();
    let dom = String::from_utf8_lossy(&out.stdout);
    assert!(
        dom.contains("Example Domain"),
        "dom: {dom}\nstderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let mut seen = Vec::new();
    while let Ok(Some(e)) = tokio::time::timeout(Duration::from_millis(500), p.events.recv()).await
    {
        seen.push(e);
    }
    assert!(seen.iter().any(|e| matches!(e,
        ProxyEvent::Request { request } if request.url == "https://example.com/")));
    assert!(seen.iter().any(|e| matches!(e,
        ProxyEvent::Response { response, .. } if response.body.text.as_deref().is_some_and(|t| t.contains("Example Domain")))));
}
