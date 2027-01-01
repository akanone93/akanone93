// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The listener for callers from outside, over real connections.

#![allow(
    clippy::unwrap_used,
    clippy::disallowed_methods,
    reason = "a test fails loudly and ends its own tasks"
)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use hyper::Method;
use kit_ids::SystemClock;
use kit_wire::public::{Arrived, Bounds, Handler, PublicCertificate, Reply, serve};
use rustls::pki_types::{PrivateKeyDer, ServerName};
use rustls::sign::CertifiedKey;
use rustls::{ClientConfig, ProtocolVersion, RootCertStore};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

#[derive(Debug)]
struct Fixed(Arc<CertifiedKey>);

impl PublicCertificate for Fixed {
    fn now(&self) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }
}

/// Answers with the content; `/slow` takes two seconds and `/broken` names an impossible header.
struct Echo;

impl Handler for Echo {
    fn most(&self, method: &Method, path: &str) -> Option<usize> {
        (method == Method::POST && path != "/unknown").then_some(16)
    }

    async fn answer(&self, arrived: Arrived) -> Reply {
        if arrived.path == "/slow" {
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
        let mut reply = Reply::plain(200);
        if arrived.path == "/broken" {
            reply.headers.push(("a b".to_owned(), "c".to_owned()));
        }
        reply.body = arrived.body.to_vec();
        reply
    }
}

struct Site {
    at: SocketAddr,
    roots: RootCertStore,
    stop: Option<oneshot::Sender<()>>,
    served: JoinHandle<()>,
}

const BOUNDS: Bounds = Bounds {
    connections: 10,
    per_address: 3,
    per_minute: 1_000,
    time: Duration::from_secs(5),
};

impl Site {
    async fn new(bounds: Bounds) -> Self {
        let made = rcgen::generate_simple_self_signed(vec!["edge.test".to_owned()]).unwrap();
        let der = made.cert.der().clone();
        let key = PrivateKeyDer::try_from(made.signing_key.serialize_der()).unwrap();
        let provider = rustls::crypto::aws_lc_rs::default_provider();
        let own = CertifiedKey::from_der(vec![der.clone()], key, &provider).unwrap();
        let mut roots = RootCertStore::empty();
        roots.add(der).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap();
        let (stop, stopped) = oneshot::channel::<()>();
        let served = tokio::spawn(async move {
            let source = Arc::new(Fixed(Arc::new(own)));
            let stop = async move { drop(stopped.await) };
            let clock = Arc::new(SystemClock);
            let grace = Duration::from_secs(3);
            let done = serve(Echo, (source, clock), bounds, listener, stop, grace);
            done.await.unwrap();
        });
        Self {
            at,
            roots,
            stop: Some(stop),
            served,
        }
    }

    async fn open(&self) -> std::io::Result<TlsStream<TcpStream>> {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(self.roots.clone())
            .with_no_client_auth();
        let socket = TcpStream::connect(self.at).await?;
        let name = ServerName::try_from("edge.test").unwrap();
        TlsConnector::from(Arc::new(config))
            .connect(name, socket)
            .await
    }

    async fn ask(&self, request: &str) -> String {
        let mut stream = self.open().await.unwrap();
        ask_on(&mut stream, request).await
    }
}

/// Sends a request and reads until the other side is quiet or closes.
async fn ask_on(stream: &mut TlsStream<TcpStream>, request: &str) -> String {
    stream.write_all(request.as_bytes()).await.unwrap();
    let (mut all, mut part) = (Vec::new(), [0; 4096]);
    loop {
        let read = tokio::time::timeout(Duration::from_millis(3_000), stream.read(&mut part));
        match read.await {
            Ok(Ok(size)) if size > 0 => all.extend_from_slice(part.get(..size).unwrap()),
            _ => break,
        }
        if all.ends_with(b"END") || all.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    String::from_utf8_lossy(&all).into_owned()
}

fn post(path: &str, body: &str) -> String {
    let length = body.len();
    format!("POST {path} HTTP/1.1\r\nhost: edge.test\r\ncontent-length: {length}\r\n\r\n{body}")
}

fn status(answer: &str) -> &str {
    answer.split(' ').nth(1).unwrap_or("none")
}

// Verifies: SCR-070.
#[tokio::test]
async fn a_request_is_answered_over_the_newest_tls_and_told_to_nobody_else() {
    let site = Site::new(BOUNDS).await;
    let mut stream = site.open().await.unwrap();
    let version = stream.get_ref().1.protocol_version();
    assert_eq!(version, Some(ProtocolVersion::TLSv1_3));
    let answer = ask_on(&mut stream, &post("/a", "helloEND")).await;
    assert_eq!(status(&answer), "200", "{answer}");
    for header in [
        "cache-control: no-store",
        "x-content-type-options: nosniff",
        "strict-transport-security: max-age=63072000",
    ] {
        assert!(answer.contains(header), "{answer}");
    }
    assert!(!answer.contains("server:"));
    // The connection serves the next request as well.
    assert_eq!(
        status(&ask_on(&mut stream, &post("/b", "END")).await),
        "200"
    );
    // An answer that cannot be written is no half answer.
    assert_eq!(status(&site.ask(&post("/broken", "x")).await), "500");
}

#[tokio::test]
async fn what_is_unknown_or_too_large_is_refused_before_it_is_read() {
    let site = Site::new(BOUNDS).await;
    let large = "POST /a HTTP/1.1\r\nhost: a\r\ncontent-length: 900000000\r\n\r\n";
    let unknown = "POST /unknown HTTP/1.1\r\nhost: a\r\ncontent-length: 900000000\r\n\r\n";
    assert_eq!(
        status(&site.ask(&format!("{large}{}", "x".repeat(64))).await),
        "413"
    );
    assert_eq!(status(&site.ask(unknown).await), "404");
    assert_eq!(
        status(&site.ask("GET /a HTTP/1.1\r\nhost: a\r\n\r\n").await),
        "404"
    );
    let mut many = "POST /a HTTP/1.1\r\nhost: a\r\n".to_owned();
    for n in 0..80 {
        many.extend(["h", &n.to_string(), ": v\r\n"]);
    }
    many.push_str("\r\n");
    assert_eq!(status(&site.ask(&many).await), "431");
}

#[tokio::test]
async fn one_address_has_its_share_of_requests_and_connections() {
    let site = Site::new(Bounds {
        per_minute: 4,
        ..BOUNDS
    })
    .await;
    let mut held = Vec::new();
    for _ in 0..3 {
        held.push(site.open().await.unwrap());
    }
    assert!(
        site.open().await.is_err(),
        "a fourth connection of one address"
    );
    drop(held.pop());
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut stream = site.open().await.unwrap();
    let mut all = Vec::new();
    for _ in 0..5 {
        let answer = ask_on(&mut stream, &post("/a", "END")).await;
        all.push(status(&answer).to_owned());
    }
    assert_eq!(all, ["200", "200", "200", "200", "429"]);
}

#[tokio::test]
async fn slow_work_ends_in_time_and_a_stop_lets_it_finish() {
    let short = Site::new(Bounds {
        time: Duration::from_millis(300),
        ..BOUNDS
    })
    .await;
    assert_eq!(status(&short.ask(&post("/slow", "x")).await), "503");

    let mut site = Site::new(BOUNDS).await;
    let mut stream = site.open().await.unwrap();
    let stop = site.stop.take().unwrap();
    let asked = post("/slow", "END");
    let work = ask_on(&mut stream, &asked);
    let stopped = async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        stop.send(()).unwrap();
    };
    let (answer, ()) = tokio::join!(work, stopped);
    assert_eq!(status(&answer), "200");
    site.served.await.unwrap();
    assert!(TcpStream::connect(site.at).await.is_err());
}
