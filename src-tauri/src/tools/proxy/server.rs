//! The intercepting proxy: an HTTP/1.1 listener that forwards plain-HTTP requests, and for
//! `CONNECT` tunnels terminates TLS with a certificate from [`CertAuthority`] so the HTTPS
//! requests inside can be recorded too. Every exchange is reported through the event sink.
//! No Tauri types here, so it can be tested directly.

use std::convert::Infallible;
use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use futures::Stream;
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt, Full, StreamBody};
use hyper::body::{Frame, Incoming};
use hyper::header::{self, HeaderMap, HeaderName, HeaderValue};
use hyper::http::uri::Authority;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tokio_util::sync::CancellationToken;

use super::ca::CertAuthority;
use super::capture::{captured_body, BodyRecorder, MAX_CAPTURE};
use super::models::{CapturedRequest, CapturedResponse, HeaderPair, ProxyEvent};
use super::scope::{in_scope, SharedScope};
use crate::error::error_chain;

pub type EventSink = Arc<dyn Fn(ProxyEvent) + Send + Sync>;
type BoxError = Box<dyn std::error::Error + Send + Sync>;
pub type ProxyBody = UnsyncBoxBody<Bytes, BoxError>;

/// Host name answered by the proxy itself (info page and CA download), like Burp's `http://burp`.
pub const MAGIC_HOST: &str = "wdt.proxy";

pub struct ProxyContext {
    /// Upstream client: no redirects, no automatic decompression, no cookie store.
    pub client: reqwest::Client,
    pub ca: Arc<CertAuthority>,
    pub sink: EventSink,
    /// Port the proxy listens on (requests to itself are answered locally, not forwarded).
    pub port: u16,
    /// Hosts whose requests are recorded (all when empty); read on every request.
    pub scope: SharedScope,
    /// Cancelled when the proxy stops: ends CONNECT tunnels (which outlive the connection that
    /// opened them) and silences events from exchanges still finishing.
    shutdown: CancellationToken,
    next_id: AtomicU64,
}

impl ProxyContext {
    pub fn new(
        client: reqwest::Client,
        ca: Arc<CertAuthority>,
        sink: EventSink,
        port: u16,
        scope: SharedScope,
    ) -> Self {
        ProxyContext {
            client,
            ca,
            sink,
            port,
            scope,
            shutdown: CancellationToken::new(),
            next_id: AtomicU64::new(1),
        }
    }

    fn emit(&self, event: ProxyEvent) {
        if self.shutdown.is_cancelled() {
            return;
        }
        (self.sink)(event);
    }

    /// Whether a request to `url` is recorded (its host is in scope).
    pub fn records(&self, url: &str) -> bool {
        let host = url::Url::parse(url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_default();
        let scope = self.scope.read().unwrap_or_else(|e| e.into_inner());
        in_scope(&scope, &host)
    }
}

/// Where the requests of a connection go.
#[derive(Clone, Debug)]
enum Target {
    /// A connection from the browser to the proxy: requests carry absolute URLs (or CONNECT).
    Proxy,
    /// Inside a CONNECT tunnel: requests carry paths; scheme and authority come from the tunnel.
    Tunnel {
        scheme: &'static str,
        authority: Authority,
    },
}

/// Accepts connections until `token` is cancelled; open connections and tunnels are closed then
/// too, and no further events are emitted.
pub async fn serve(listener: TcpListener, ctx: Arc<ProxyContext>, token: CancellationToken) {
    loop {
        tokio::select! {
            _ = token.cancelled() => {
                ctx.shutdown.cancel();
                break;
            }
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => {
                    let _ = stream.set_nodelay(true);
                    let ctx = Arc::clone(&ctx);
                    let token = token.clone();
                    tokio::spawn(async move {
                        tokio::select! {
                            _ = token.cancelled() => {}
                            _ = serve_http(stream, ctx, Target::Proxy) => {}
                        }
                    });
                }
                Err(e) => {
                    eprintln!("proxy: accept failed: {e}");
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
            },
        }
    }
}

async fn serve_http<IO>(io: IO, ctx: Arc<ProxyContext>, target: Target)
where
    IO: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let svc = service_fn(move |req| {
        let ctx = Arc::clone(&ctx);
        let target = target.clone();
        async move { Ok::<_, Infallible>(handle(req, ctx, target).await) }
    });
    let conn = hyper::server::conn::http1::Builder::new()
        .preserve_header_case(true)
        .serve_connection(TokioIo::new(io), svc)
        .with_upgrades();
    // Errors here are the browser closing connections, malformed requests and the like.
    let _ = conn.await;
}

async fn handle(
    req: Request<Incoming>,
    ctx: Arc<ProxyContext>,
    target: Target,
) -> Response<ProxyBody> {
    let url = match &target {
        Target::Proxy if req.method() == Method::CONNECT => return connect(req, ctx),
        Target::Proxy => {
            let uri = req.uri();
            match (uri.scheme_str(), uri.authority()) {
                (Some(_), Some(a)) if !is_self(a, ctx.port) => uri.to_string(),
                // Origin-form (the proxy was opened directly), the magic host or the proxy itself.
                _ => return local_page(req.uri().path(), &ctx),
            }
        }
        Target::Tunnel { scheme, authority } => {
            let default_port = if *scheme == "https" { 443 } else { 80 };
            let host = if authority.port_u16() == Some(default_port) {
                authority.host().to_string()
            } else {
                authority.to_string()
            };
            let path = req
                .uri()
                .path_and_query()
                .map(|p| p.as_str())
                .unwrap_or("/");
            format!("{scheme}://{host}{path}")
        }
    };
    forward(req, url, &ctx).await
}

fn is_self(authority: &Authority, port: u16) -> bool {
    let host = authority
        .host()
        .trim_start_matches('[')
        .trim_end_matches(']');
    if host.eq_ignore_ascii_case(MAGIC_HOST) {
        return true;
    }
    let loopback = host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    loopback && authority.port_u16().unwrap_or(80) == port
}

/// Answers `CONNECT host:port` with 200 and handles the tunnel once hyper hands it over.
fn connect(req: Request<Incoming>, ctx: Arc<ProxyContext>) -> Response<ProxyBody> {
    let Some(authority) = req.uri().authority().cloned() else {
        return text_response(StatusCode::BAD_REQUEST, "CONNECT needs host:port");
    };
    // The tunnel runs in its own task, detached from the connection's: stop it on shutdown.
    let shutdown = ctx.shutdown.clone();
    tokio::spawn(async move {
        let run = async {
            match hyper::upgrade::on(req).await {
                Ok(upgraded) => tunnel(TokioIo::new(upgraded), authority, ctx).await,
                Err(e) => eprintln!("proxy: CONNECT upgrade failed: {e}"),
            }
        };
        tokio::select! {
            _ = shutdown.cancelled() => {}
            _ = run => {}
        }
    });
    Response::new(empty())
}

async fn tunnel<IO>(mut io: IO, authority: Authority, ctx: Arc<ProxyContext>)
where
    IO: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let mut first = [0u8; 1];
    match io.read(&mut first).await {
        Ok(1) => {}
        _ => return,
    }
    let io = Prefixed::new(first.to_vec(), io);
    if first[0] != 0x16 {
        // Not a TLS handshake: plain HTTP through the tunnel.
        let target = Target::Tunnel {
            scheme: "http",
            authority,
        };
        return serve_http(io, ctx, target).await;
    }

    let host = authority.host().to_string();
    let config = match ctx.ca.server_config(&host) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("proxy: {e}");
            return;
        }
    };
    match TlsAcceptor::from(config).accept(io).await {
        Ok(tls) => {
            let target = Target::Tunnel {
                scheme: "https",
                authority,
            };
            serve_http(tls, ctx, target).await;
        }
        // Usually the browser rejecting the certificate (CA not trusted).
        Err(e) => eprintln!("proxy: TLS handshake with the browser failed for {host}: {e}"),
    }
}

/// Headers that apply to one connection only and are not forwarded (RFC 9110 §7.6.1).
const HOP_BY_HOP: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-connection",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// `headers` without hop-by-hop headers (including those named in `Connection`) and, for
/// requests, without `Host` (the client sets it from the URL).
pub fn forwardable_headers(headers: &HeaderMap, is_request: bool) -> HeaderMap {
    let listed: Vec<String> = headers
        .get_all(header::CONNECTION)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let mut out = HeaderMap::with_capacity(headers.len());
    for (name, value) in headers {
        let n = name.as_str();
        if HOP_BY_HOP.contains(&n)
            || listed.iter().any(|l| l == n)
            || (is_request && name == header::HOST)
        {
            continue;
        }
        out.append(name.clone(), value.clone());
    }
    out
}

pub fn header_pairs(headers: &HeaderMap) -> Vec<HeaderPair> {
    headers
        .iter()
        .map(|(n, v)| HeaderPair {
            name: n.as_str().to_string(),
            value: String::from_utf8_lossy(v.as_bytes()).into_owned(),
        })
        .collect()
}

fn header_str<'a>(headers: &'a HeaderMap, name: &HeaderName) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

async fn forward(
    req: Request<Incoming>,
    url: String,
    ctx: &Arc<ProxyContext>,
) -> Response<ProxyBody> {
    let started = Instant::now();
    // Out-of-scope requests are forwarded the same way, but nothing is recorded or reported.
    let record = ctx.records(&url);
    let id = if record {
        ctx.next_id.fetch_add(1, Ordering::Relaxed)
    } else {
        0
    };
    let (parts, body) = req.into_parts();
    let elapsed = |started: Instant| started.elapsed().as_millis() as u64;

    let body_result = body.collect().await.map(|c| c.to_bytes());
    let body_bytes = body_result.as_ref().cloned().unwrap_or_default();
    let shown = &body_bytes[..body_bytes.len().min(MAX_CAPTURE)];
    if record {
        ctx.emit(ProxyEvent::Request {
            request: CapturedRequest {
                id,
                started_at: now_ms(),
                method: parts.method.to_string(),
                url: url.clone(),
                headers: header_pairs(&parts.headers),
                body: captured_body(
                    shown,
                    body_bytes.len() as u64,
                    header_str(&parts.headers, &header::CONTENT_ENCODING),
                    header_str(&parts.headers, &header::CONTENT_TYPE),
                ),
            },
        });
    }
    let fail = |error: String, status: StatusCode| {
        if record {
            ctx.emit(ProxyEvent::Failed {
                id,
                error: error.clone(),
                duration_ms: elapsed(started),
                response: None,
            });
        }
        text_response(status, &format!("Web Debug Toolbox proxy: {error}"))
    };

    if let Err(e) = body_result {
        return fail(
            format!("could not read the request body: {}", error_chain(&e)),
            StatusCode::BAD_REQUEST,
        );
    }
    if parts.headers.contains_key(header::UPGRADE) {
        return fail(
            "WebSocket and other protocol upgrades are not supported by the proxy yet".into(),
            StatusCode::NOT_IMPLEMENTED,
        );
    }

    let mut upstream = ctx
        .client
        .request(parts.method.clone(), &url)
        .headers(forwardable_headers(&parts.headers, true));
    if !body_bytes.is_empty() || parts.headers.contains_key(header::CONTENT_LENGTH) {
        upstream = upstream.body(body_bytes);
    }
    let resp = match upstream.send().await {
        Ok(r) => r,
        Err(e) => {
            return fail(
                format!("could not reach {url}: {}", error_chain(&e)),
                StatusCode::BAD_GATEWAY,
            )
        }
    };

    let status = resp.status();
    let headers = resp.headers().clone();
    let no_body = parts.method == Method::HEAD
        || status == StatusCode::NO_CONTENT
        || status == StatusCode::NOT_MODIFIED
        || status.is_informational();
    let tee = Tee {
        inner: Box::pin(resp.bytes_stream()),
        state: record.then(|| TeeState {
            id,
            recorder: BodyRecorder::default(),
            status: status.as_u16(),
            content_encoding: header_str(&headers, &header::CONTENT_ENCODING).map(str::to_string),
            content_type: header_str(&headers, &header::CONTENT_TYPE).map(str::to_string),
            expected_len: if no_body {
                Some(0)
            } else {
                header_str(&headers, &header::CONTENT_LENGTH).and_then(|v| v.trim().parse().ok())
            },
            headers: header_pairs(&headers),
            started,
            sink: Arc::clone(&ctx.sink),
        }),
    };

    let mut builder = Response::builder().status(status);
    if let Some(h) = builder.headers_mut() {
        *h = forwardable_headers(&headers, false);
    }
    builder
        .body(BodyExt::boxed_unsync(StreamBody::new(tee)))
        .unwrap_or_else(|e| {
            text_response(
                StatusCode::BAD_GATEWAY,
                &format!("Web Debug Toolbox proxy: {e}"),
            )
        })
}

/// Forwards the upstream body to the browser while recording it; reports the exchange when the
/// body ends, fails, or is dropped (the browser went away).
struct Tee {
    inner: Pin<Box<dyn Stream<Item = reqwest::Result<Bytes>> + Send>>,
    state: Option<TeeState>,
}

struct TeeState {
    id: u64,
    recorder: BodyRecorder,
    status: u16,
    headers: Vec<HeaderPair>,
    content_encoding: Option<String>,
    content_type: Option<String>,
    expected_len: Option<u64>,
    started: Instant,
    sink: EventSink,
}

impl TeeState {
    fn finish(self, error: Option<String>) {
        let response = CapturedResponse {
            status: self.status,
            headers: self.headers,
            body: self.recorder.finish(
                self.content_encoding.as_deref(),
                self.content_type.as_deref(),
            ),
            duration_ms: self.started.elapsed().as_millis() as u64,
        };
        let event = match error {
            None => ProxyEvent::Response {
                id: self.id,
                response,
            },
            Some(error) => ProxyEvent::Failed {
                id: self.id,
                error,
                duration_ms: response.duration_ms,
                response: Some(response),
            },
        };
        (self.sink)(event);
    }
}

impl Stream for Tee {
    type Item = Result<Frame<Bytes>, BoxError>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        match self.inner.as_mut().poll_next(cx) {
            Poll::Ready(Some(Ok(chunk))) => {
                if let Some(s) = self.state.as_mut() {
                    s.recorder.push(&chunk);
                }
                Poll::Ready(Some(Ok(Frame::data(chunk))))
            }
            Poll::Ready(Some(Err(e))) => {
                let msg = format!("the response body failed: {}", error_chain(&e));
                if let Some(s) = self.state.take() {
                    s.finish(Some(msg));
                }
                Poll::Ready(Some(Err(Box::new(e))))
            }
            Poll::Ready(None) => {
                if let Some(s) = self.state.take() {
                    s.finish(None);
                }
                Poll::Ready(None)
            }
            Poll::Pending => Poll::Pending,
        }
    }
}

impl Drop for Tee {
    fn drop(&mut self) {
        if let Some(s) = self.state.take() {
            // hyper stops polling once Content-Length bytes are written; that is a complete body.
            if s.expected_len == Some(s.recorder.size()) {
                s.finish(None);
            } else {
                s.finish(Some(
                    "the browser closed the connection before the response was complete".into(),
                ));
            }
        }
    }
}

/// The proxy's own pages: `/ca.crt` downloads the CA certificate, anything else is an info page.
fn local_page(path: &str, ctx: &ProxyContext) -> Response<ProxyBody> {
    if path == "/ca.crt" || path == "/cert" {
        return Response::builder()
            .header(header::CONTENT_TYPE, "application/x-x509-ca-cert")
            .header(
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"web-debug-toolbox-ca.crt\"",
            )
            .body(full(ctx.ca.cert_pem().to_string()))
            .unwrap_or_else(|_| {
                text_response(StatusCode::INTERNAL_SERVER_ERROR, "CA unavailable")
            });
    }
    let html = format!(
        "<!doctype html><meta charset=\"utf-8\"><title>Web Debug Toolbox proxy</title>\
         <h1>Web Debug Toolbox proxy</h1><p>The proxy is running on port {}.</p>\
         <p>To see HTTPS traffic, trust the <a href=\"/ca.crt\">CA certificate</a> in your browser \
         (Firefox: Settings → Privacy &amp; Security → Certificates → View Certificates → \
         Authorities → Import, then tick \"Trust this CA to identify websites\").</p>",
        ctx.port
    );
    Response::builder()
        .header(
            header::CONTENT_TYPE,
            HeaderValue::from_static("text/html; charset=utf-8"),
        )
        .body(full(html))
        .unwrap_or_else(|_| text_response(StatusCode::INTERNAL_SERVER_ERROR, "proxy"))
}

fn empty() -> ProxyBody {
    full(Bytes::new())
}

fn full(b: impl Into<Bytes>) -> ProxyBody {
    Full::new(b.into())
        .map_err(|never| match never {})
        .boxed_unsync()
}

fn text_response(status: StatusCode, text: &str) -> Response<ProxyBody> {
    let mut resp = Response::new(full(text.to_string()));
    *resp.status_mut() = status;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    resp
}

/// An IO whose first bytes were already read (to sniff TLS); they are replayed before the rest.
pub struct Prefixed<IO> {
    prefix: Vec<u8>,
    pos: usize,
    io: IO,
}

impl<IO> Prefixed<IO> {
    pub fn new(prefix: Vec<u8>, io: IO) -> Self {
        Prefixed { prefix, pos: 0, io }
    }
}

impl<IO: AsyncRead + Unpin> AsyncRead for Prefixed<IO> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.pos < self.prefix.len() {
            let n = (self.prefix.len() - self.pos).min(buf.remaining());
            let start = self.pos;
            buf.put_slice(&self.prefix[start..start + n]);
            self.pos += n;
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut self.io).poll_read(cx, buf)
    }
}

impl<IO: AsyncWrite + Unpin> AsyncWrite for Prefixed<IO> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.io).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.io).poll_write_vectored(cx, bufs)
    }

    fn is_write_vectored(&self) -> bool {
        self.io.is_write_vectored()
    }
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod tests;
