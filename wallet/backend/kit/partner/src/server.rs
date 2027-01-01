// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! TLS 1.3 with a certificate of both sides, and one request over it. A connector program and a
//! gate have exactly one caller each, which the call table of the kit does not know, so the
//! check stands here.

use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{BodyExt as _, Full, Limited};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use kit_ids::{Clock as _, SystemClock};
use kit_wire::tls::{CertificateSource, FolderSource};
use rustls::pki_types::CertificateDer;
use rustls::server::{ClientHello, ResolvesServerCert, WebPkiClientVerifier};
use rustls::sign::CertifiedKey;
use rustls::{RootCertStore, ServerConfig};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;
use tokio_rustls::TlsAcceptor;
use x509_parser::extensions::GeneralName;

/// The most connections at a time. Each waits for an external system, so that this is also the
/// most requests that are under way.
const CONNECTIONS: usize = 256;
/// The most bytes of one request.
const MOST_REQUEST: usize = 1 << 20;
const HANDSHAKE: Duration = Duration::from_secs(5);
const HEADERS: Duration = Duration::from_secs(10);
/// The longest life of a certificate in seconds.
const LIFE: i64 = 3600;

/// Status and body of an answer; without one the connection is closed.
pub type Answer = Pin<Box<dyn Future<Output = Option<(u16, Vec<u8>)>> + Send>>;

/// What answers a request.
pub trait Take: Send + Sync + 'static {
    /// One request by its path.
    fn take(self: Arc<Self>, path: String, body: Bytes) -> Answer;
}

/// Who listens, and for whom.
#[derive(Debug)]
pub struct Door {
    /// The own certificate, the authority and the withdrawn ones.
    pub source: Arc<FolderSource>,
    /// The identity of the only caller.
    pub caller: String,
}

#[derive(Debug)]
struct Own(Arc<FolderSource>);

impl ResolvesServerCert for Own {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        self.0.own()
    }
}

/// The settings of TLS with the authority of now.
fn config(source: &Arc<FolderSource>) -> Option<ServerConfig> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut roots = RootCertStore::empty();
    roots.add(source.authority()?).ok()?;
    let verifier = WebPkiClientVerifier::builder_with_provider(Arc::new(roots), provider.clone())
        .build()
        .ok()?;
    let config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .ok()?
        .with_client_cert_verifier(verifier)
        .with_cert_resolver(Arc::new(Own(source.clone())));
    Some(config)
}

/// Whether the certificate names exactly the caller, lives for one hour at the most and was not
/// withdrawn. Its chain and time are checked by the handshake.
fn is_caller(door: &Door, certificate: &CertificateDer<'_>) -> bool {
    if door.source.withdrawn(certificate) {
        return false;
    }
    let Ok((_, parsed)) = x509_parser::parse_x509_certificate(certificate) else {
        return false;
    };
    let validity = parsed.validity();
    let life = validity
        .not_after
        .timestamp()
        .checked_sub(validity.not_before.timestamp());
    let now = SystemClock.now().unix_millis();
    let valid = validity.not_after.timestamp().checked_mul(1000);
    if !life.is_some_and(|life| life > 0 && life <= LIFE) || valid.is_none_or(|end| now >= end) {
        return false;
    }
    let Ok(Some(alternative)) = parsed.subject_alternative_name() else {
        return false;
    };
    let names = &alternative.value.general_names;
    matches!(names.as_slice(), [GeneralName::URI(name)] if *name == door.caller)
}

/// Accepts until the task is dropped.
pub async fn serve<T: Take>(door: Door, take: Arc<T>, listener: TcpListener) {
    let door = Arc::new(door);
    let mut open = JoinSet::new();
    loop {
        let Ok((socket, _)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        while open.try_join_next().is_some() {}
        if open.len() < CONNECTIONS {
            open.spawn(connection(door.clone(), take.clone(), socket));
        }
    }
}

async fn connection<T: Take>(door: Arc<Door>, take: Arc<T>, socket: TcpStream) {
    let Some(config) = config(&door.source) else {
        return;
    };
    let accept = TlsAcceptor::from(Arc::new(config)).accept(socket);
    let Ok(Ok(stream)) = tokio::time::timeout(HANDSHAKE, accept).await else {
        return;
    };
    let first = stream
        .get_ref()
        .1
        .peer_certificates()
        .and_then(<[_]>::first);
    if !first.is_some_and(|certificate| is_caller(&door, certificate)) {
        return;
    }
    let service = service_fn(move |request: hyper::Request<hyper::body::Incoming>| {
        let take = take.clone();
        async move {
            let path = request.uri().path().to_owned();
            let body = Limited::new(request.into_body(), MOST_REQUEST);
            let body = body.collect().await.map_err(|_| "body")?.to_bytes();
            let (status, body) = take.take(path, body).await.ok_or("no answer")?;
            let mut response = hyper::Response::new(Full::new(Bytes::from(body)));
            *response.status_mut() = hyper::StatusCode::from_u16(status).map_err(|_| "status")?;
            Ok::<_, &'static str>(response)
        }
    });
    // One request each, so that no connection outlives its certificate.
    let exchange = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(HEADERS)
        .keep_alive(false)
        .serve_connection(TokioIo::new(stream), service);
    drop(exchange.await);
}
