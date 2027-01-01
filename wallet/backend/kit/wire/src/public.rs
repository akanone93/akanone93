// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The listener of a program of the edge, for callers that nobody has proven yet: TLS 1.3,
//! HTTP/1.1, and a limit for everything a caller can use up (connections, requests, bytes and
//! time). What a request means is decided by its [`Handler`].

use std::convert::Infallible;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{BodyExt as _, Full, Limited};
use hyper::body::Incoming;
use hyper::header::{
    CACHE_CONTROL, CONNECTION, HeaderValue, RETRY_AFTER, STRICT_TRANSPORT_SECURITY,
    X_CONTENT_TYPE_OPTIONS,
};
use hyper::server::conn::http1;
use hyper::{HeaderMap, Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use kit_ids::Instant;
use kit_request::{Counter, Edge, EdgeLimits, Window};
use rustls::ServerConfig;
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use rustls::version::TLS13;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio_rustls::TlsAcceptor;

use crate::tls::Time;

const HANDSHAKE: Duration = Duration::from_secs(5);
const HEADERS: Duration = Duration::from_secs(5);
/// The most bytes of all headers together, and their most number.
const MOST_HEAD: usize = 16 * 1024;
const MOST_HEADERS: usize = 64;
/// The most addresses that are counted one by one.
const ADDRESSES: usize = 200_000;
/// A network gives one customer at least this part of an address of version 6.
const NETWORK: u128 = !0xffff_ffff_ffff_ffff;

/// The public certificate (K-46), asked at every handshake, so that an exchange needs no pause.
pub trait PublicCertificate: std::fmt::Debug + Send + Sync + 'static {
    /// The certificate and key of now.
    fn now(&self) -> Option<Arc<CertifiedKey>>;
}

#[derive(Debug)]
struct Present(Arc<dyn PublicCertificate>);

impl ResolvesServerCert for Present {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        self.0.now()
    }
}

/// What callers can use up.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    /// The most connections at a time.
    pub connections: u32,
    /// The most of them for one address.
    pub per_address: u32,
    /// Requests of one address in a minute (`api.ratePerAddress`).
    pub per_minute: u32,
    /// The longest time from the first byte of a request to the last one of its answer.
    pub time: Duration,
}

/// One request, read whole.
pub struct Arrived {
    /// The address of the other side.
    pub from: IpAddr,
    /// When it arrived.
    pub at: Instant,
    /// The method.
    pub method: Method,
    /// The path without a query.
    pub path: String,
    /// The query, if there is one.
    pub query: Option<String>,
    /// The headers.
    pub headers: HeaderMap,
    /// The content.
    pub body: Bytes,
}

/// An answer.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reply {
    /// The status; 0 or any other that is none becomes 500.
    pub status: u16,
    /// Headers besides those that every answer has.
    pub headers: Vec<(String, String)>,
    /// The content.
    pub body: Vec<u8>,
}

impl Reply {
    /// An answer without content.
    #[must_use]
    pub fn plain(status: u16) -> Self {
        Self {
            status,
            ..Self::default()
        }
    }
}

/// What a program of the edge does with a request.
pub trait Handler: Send + Sync + 'static {
    /// The most bytes of the content of a request with this method and path, asked before any
    /// of them is read; nothing refuses the request with 404.
    fn most(&self, method: &Method, path: &str) -> Option<usize>;
    /// The answer.
    fn answer(&self, arrived: Arrived) -> impl Future<Output = Reply> + Send;
}

fn response(reply: Reply) -> Response<Full<Bytes>> {
    let status = StatusCode::from_u16(reply.status).ok();
    let whole = status.and_then(|status| {
        let mut answer = Response::builder().status(status);
        for (name, value) in reply.headers {
            answer = answer.header(name, value);
        }
        answer.body(Full::new(Bytes::from(reply.body))).ok()
    });
    let mut answer = whole.unwrap_or_else(|| {
        let mut broken = Response::new(Full::default());
        *broken.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
        broken
    });
    let always = [
        (CACHE_CONTROL, "no-store"),
        (X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (STRICT_TRANSPORT_SECURITY, "max-age=63072000"),
    ];
    for (name, value) in always {
        let headers = answer.headers_mut();
        headers.insert(name, HeaderValue::from_static(value));
    }
    answer
}

/// A refusal before the whole request was read; the rest of it is not waited for.
fn early(status: u16) -> Response<Full<Bytes>> {
    let mut answer = response(Reply::plain(status));
    let close = HeaderValue::from_static("close");
    answer.headers_mut().insert(CONNECTION, close);
    answer
}

/// The name under which an address is counted.
fn counted(from: IpAddr) -> String {
    match from.to_canonical() {
        IpAddr::V6(v6) => Ipv6Addr::from_bits(v6.to_bits() & NETWORK).to_string(),
        v4 @ IpAddr::V4(_) => v4.to_string(),
    }
}

struct Site<H> {
    handler: H,
    edge: Edge,
    asked: Counter<String>,
    bounds: Bounds,
    time: Time,
}

impl<H: Handler> Site<H> {
    async fn answer(&self, from: IpAddr, request: Request<Incoming>) -> Response<Full<Bytes>> {
        let at = self.time.now();
        let window = Window {
            limit: self.bounds.per_minute,
            span: Duration::from_secs(60),
        };
        if let Err(after) = self.asked.take(&counted(from), window, 1, at) {
            let mut answer = early(429);
            let after = HeaderValue::from(after.as_secs().max(1));
            answer.headers_mut().insert(RETRY_AFTER, after);
            return answer;
        }
        let (head, body) = request.into_parts();
        let Some(most) = self.handler.most(&head.method, head.uri.path()) else {
            return early(404);
        };
        let whole = async {
            let reading = Limited::new(body, most).collect();
            let body = match self.edge.arrive(reading).await {
                Ok(Ok(body)) => body,
                Ok(Err(_)) => return early(413),
                Err(_) => return early(408),
            };
            let arrived = Arrived {
                from: from.to_canonical(),
                at,
                method: head.method,
                path: head.uri.path().to_owned(),
                query: head.uri.query().map(str::to_owned),
                headers: head.headers,
                body: body.to_bytes(),
            };
            response(self.handler.answer(arrived).await)
        };
        let answered = tokio::time::timeout(self.bounds.time, whole).await;
        answered.unwrap_or_else(|_| early(503))
    }

    async fn connection(
        self: Arc<Self>,
        tls: TlsAcceptor,
        socket: TcpStream,
        from: IpAddr,
        mut stop: watch::Receiver<bool>,
    ) {
        let accepted = tokio::time::timeout(HANDSHAKE, tls.accept(socket)).await;
        let Ok(Ok(stream)) = accepted else {
            return;
        };
        let service = hyper::service::service_fn(move |request| {
            let site = self.clone();
            async move { Ok::<_, Infallible>(site.answer(from, request).await) }
        });
        let mut builder = http1::Builder::new();
        builder
            .timer(TokioTimer::new())
            .header_read_timeout(HEADERS)
            .max_buf_size(MOST_HEAD)
            .max_headers(MOST_HEADERS);
        let mut served = std::pin::pin!(builder.serve_connection(TokioIo::new(stream), service));
        tokio::select! {
            _ = served.as_mut() => return,
            _ = stop.wait_for(|stop| *stop) => {}
        }
        served.as_mut().graceful_shutdown();
        drop(served.await);
    }
}

fn config(source: Arc<dyn PublicCertificate>) -> Result<ServerConfig, rustls::Error> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&TLS13])?
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(Present(source)));
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    // A request that is repeated from the record of an attacker never begins before the handshake
    // ended.
    config.max_early_data_size = 0;
    Ok(config)
}

/// The TLS of the next connection. It is asked again for each one, so that an exchanged
/// certificate counts at once; without one the connection is not accepted.
pub type Entry = Arc<dyn Fn() -> Option<Arc<ServerConfig>> + Send + Sync>;

/// As [`serve_entry`], open to everybody with this certificate.
///
/// # Errors
/// If TLS cannot be set up, or as [`serve_entry`].
pub async fn serve<H: Handler>(
    handler: H,
    (source, time): (Arc<dyn PublicCertificate>, Time),
    bounds: Bounds,
    listener: TcpListener,
    stop: impl Future<Output = ()>,
    grace: Duration,
) -> Result<(), rustls::Error> {
    let tls = Arc::new(config(source)?);
    let entry: Entry = Arc::new(move || Some(tls.clone()));
    serve_entry(handler, (entry, time), bounds, listener, stop, grace).await
}

/// Accepts until `stop` ends, then lets what runs end within `grace`.
///
/// # Errors
/// For limits that let one address take every connection.
pub async fn serve_entry<H: Handler>(
    handler: H,
    (entry, time): (Entry, Time),
    bounds: Bounds,
    listener: TcpListener,
    stop: impl Future<Output = ()>,
    grace: Duration,
) -> Result<(), rustls::Error> {
    let limits = EdgeLimits {
        connections: bounds.connections,
        per_address: bounds.per_address,
        header: MOST_HEAD,
        body: 0,
    };
    let refused = || rustls::Error::General("the limits of connections".to_owned());
    let edge = Edge::new(limits).ok_or_else(refused)?;
    let site = Arc::new(Site {
        handler,
        edge,
        asked: Counter::new(ADDRESSES),
        bounds,
        time,
    });
    let (stopping, stopped) = watch::channel(false);
    let mut running = JoinSet::new();
    let mut stop = std::pin::pin!(stop);
    loop {
        let accepted = tokio::select! {
            () = stop.as_mut() => break,
            accepted = listener.accept() => accepted,
            Some(_) = running.join_next() => continue,
        };
        let Ok((socket, from)) = accepted else {
            // Out of descriptors and the like: wait, do not spin.
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        // Without a place the connection ends before any work is done for it.
        let Ok(held) = site.edge.connect(&counted(from.ip())) else {
            continue;
        };
        let Some(tls) = entry() else {
            continue;
        };
        let work =
            site.clone()
                .connection(TlsAcceptor::from(tls), socket, from.ip(), stopped.clone());
        running.spawn(async move {
            work.await;
            drop(held);
        });
    }
    drop(listener);
    stopping.send_replace(true);
    let ended = async { while running.join_next().await.is_some() {} };
    drop(tokio::time::timeout(grace, ended).await);
    running.shutdown().await;
    Ok(())
}
