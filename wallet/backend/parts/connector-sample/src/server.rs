// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! TLS 1.3 with a certificate of both sides, and one request over it. The only caller is the
//! program `connector` of this cell; the call table of the kit does not know a connector
//! program, so the check stands here.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{BodyExt as _, Full, Limited};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use kit_ids::{Clock as _, SystemClock};
use kit_program::tls::{CertificateSource, FolderSource};
use kit_request::{Home, Part};
use rustls::pki_types::CertificateDer;
use rustls::server::{ClientHello, ResolvesServerCert, WebPkiClientVerifier};
use rustls::sign::CertifiedKey;
use rustls::{RootCertStore, ServerConfig};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;
use tokio_rustls::TlsAcceptor;
use x509_parser::extensions::GeneralName;

use crate::serve::{Answer, State};

/// The most connections at a time.
const CONNECTIONS: usize = 64;
/// The most bytes of one request.
const MOST_REQUEST: usize = 1 << 20;
const HANDSHAKE: Duration = Duration::from_secs(5);
const HEADERS: Duration = Duration::from_secs(10);
/// How long a request that gets no answer is held.
const SILENCE: Duration = Duration::from_secs(30);
/// The longest life of a certificate in seconds.
const LIFE: i64 = 3600;

pub(crate) struct Server {
    pub(crate) source: Arc<FolderSource>,
    pub(crate) home: Home,
    pub(crate) state: Mutex<State>,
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

/// Whether the certificate names exactly the program `connector` of this cell, lives for one
/// hour at the most and was not withdrawn. Its chain and time are checked by the handshake.
fn is_connector(source: &FolderSource, home: Home, certificate: &CertificateDer<'_>) -> bool {
    if source.withdrawn(certificate) {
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
    let wanted = home.identity(Part::Shared("connector"));
    let names = &alternative.value.general_names;
    matches!(names.as_slice(), [GeneralName::URI(name)] if *name == wanted)
}

/// Accepts until the task is dropped.
pub(crate) async fn serve(server: Arc<Server>, listener: TcpListener) {
    let mut open = JoinSet::new();
    loop {
        let Ok((socket, _)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        while open.try_join_next().is_some() {}
        if open.len() < CONNECTIONS {
            open.spawn(connection(server.clone(), socket));
        }
    }
}

async fn connection(server: Arc<Server>, socket: TcpStream) {
    let Some(config) = config(&server.source) else {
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
    if !first.is_some_and(|c| is_connector(&server.source, server.home, c)) {
        return;
    }
    let service = service_fn(move |request: hyper::Request<hyper::body::Incoming>| {
        let server = server.clone();
        async move {
            let path = request.uri().path().to_owned();
            let body = Limited::new(request.into_body(), MOST_REQUEST);
            let body = body.collect().await.map_err(|_| "body")?.to_bytes();
            let answer = server
                .state
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(&path, &body);
            match answer {
                Answer::Said(status, body) => {
                    let mut response = hyper::Response::new(Full::new(Bytes::from(body)));
                    *response.status_mut() =
                        hyper::StatusCode::from_u16(status).map_err(|_| "status")?;
                    Ok::<_, &'static str>(response)
                }
                Answer::Broken => Err("broken"),
                Answer::Nothing => {
                    tokio::time::sleep(SILENCE).await;
                    Err("silent")
                }
            }
        }
    });
    let exchange = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(HEADERS)
        .serve_connection(TokioIo::new(stream), service);
    // A broken connection is what some scenarios ask for.
    drop(exchange.await);
}
