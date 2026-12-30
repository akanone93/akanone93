// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! TLS 1.3 with a certificate on both sides, and the two requests of a part. Who the part is
//! comes from its certificate alone: no request names it.

use std::fmt::Write as _;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use bytes::Bytes;
use http_body_util::{BodyExt as _, Full, Limited};
use hyper::body::Incoming;
use hyper_util::rt::{TokioIo, TokioTimer};
use rustls::pki_types::pem::PemObject as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, UnixTime};
use rustls::server::WebPkiClientVerifier;
use rustls::{RootCertStore, ServerConfig};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio_rustls::TlsAcceptor;

/// The longest life of a certificate of a part, in seconds.
const LONGEST: i64 = 3600;
const MOST_BODY: usize = 4096;
const MOST_CONNECTIONS: usize = 256;
const TIME: Duration = Duration::from_secs(5);

/// The watch behind the two requests.
pub(crate) struct Served<W>(pub(crate) W);

/// The listener and where its certificates lie.
pub(crate) struct Server {
    listener: TcpListener,
    certificates: PathBuf,
    /// `spiffe://<cell>.<environment>/`.
    prefix: String,
}

/// The configuration with the certificate and authority of now.
fn config(folder: &std::path::Path) -> Option<ServerConfig> {
    let pem = std::fs::read(folder.join("identity.pem")).ok()?;
    let chain: Vec<_> = CertificateDer::pem_slice_iter(&pem)
        .collect::<Result<_, _>>()
        .ok()?;
    let key = PrivateKeyDer::from_pem_slice(&pem).ok()?;
    let mut roots = RootCertStore::empty();
    let authority = CertificateDer::from_pem_file(folder.join("authority.pem")).ok()?;
    roots.add(authority).ok()?;
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let verifier =
        WebPkiClientVerifier::builder_with_provider(Arc::new(roots), provider.clone()).build();
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .ok()?
        .with_client_cert_verifier(verifier.ok()?)
        .with_single_cert(chain, key)
        .ok()?;
    config.send_tls13_tickets = 0;
    Some(config)
}

/// The first and last second of the life of a certificate, seconds since 1970. `webpki` checks the
/// period before all else, so the two extreme times make it name both ends. Any other answer
/// gives nothing.
fn lifetime(certificate: &webpki::EndEntityCert<'_>) -> Option<(i64, i64)> {
    let at = |seconds| {
        let time = UnixTime::since_unix_epoch(Duration::from_secs(seconds));
        let usage = webpki::KeyUsage::client_auth();
        certificate
            .verify_for_usage(&[], &[], &[], time, usage, None, None)
            .err()
    };
    let Some(webpki::Error::CertNotValidYet { not_before, .. }) = at(0) else {
        return None;
    };
    let Some(webpki::Error::CertExpired { not_after, .. }) = at(u64::MAX) else {
        return None;
    };
    let from = i64::try_from(not_before.as_secs()).ok()?;
    let until = i64::try_from(not_after.as_secs()).ok()?;
    Some((from, until))
}

/// Whether the subject names are this URI and nothing else: `webpki` does not show IP, mail and
/// other names, and the length of the sequence leaves no room for a second one.
fn only_name(certificate: &[u8], uri: &str) -> bool {
    // A length in DER; no name is so long that it needs more than one byte of length.
    fn wrapped(tag: u8, content: &[u8]) -> Option<Vec<u8>> {
        let length = u8::try_from(content.len()).ok()?;
        let mut all = vec![tag];
        if length >= 128 {
            all.push(0x81);
        }
        all.push(length);
        all.extend_from_slice(content);
        Some(all)
    }
    let value = wrapped(0x86, uri.as_bytes())
        .and_then(|name| wrapped(0x30, &name))
        .and_then(|names| wrapped(0x04, &names));
    let Some(value) = value else {
        return false;
    };
    // The identifier of the extension, then the mark `critical` or nothing.
    let marks: [&[u8]; 2] = [&[], &[0x01, 0x01, 0xff]];
    marks.iter().any(|mark| {
        let extension = [&[0x06, 0x03, 0x55, 0x1d, 0x11], *mark, value.as_slice()].concat();
        certificate
            .windows(extension.len())
            .any(|window| window == extension)
    })
}

/// The part that a verified certificate names: one short-lived name of this cell that nobody
/// has withdrawn. Without the list of withdrawn certificates nobody is admitted.
fn part(
    certificate: &CertificateDer<'_>,
    folder: &std::path::Path,
    prefix: &str,
) -> Option<String> {
    let withdrawn = std::fs::read_to_string(folder.join("withdrawn")).ok()?;
    let hash = digest(&SHA256, certificate);
    let hex = hash.as_ref().iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    });
    if withdrawn.lines().any(|line| line.trim() == hex) {
        return None;
    }
    let end = webpki::EndEntityCert::try_from(certificate).ok()?;
    let (from, until) = lifetime(&end)?;
    if !(1..=LONGEST).contains(&until.checked_sub(from)?) {
        return None;
    }
    let mut names = end.valid_uri_names();
    let (Some(uri), None, None) = (names.next(), names.next(), end.valid_dns_names().next()) else {
        return None;
    };
    if !only_name(certificate, uri) {
        return None;
    }
    let name = uri.strip_prefix(prefix)?;
    (!name.is_empty()).then(|| format!("{prefix}{name}"))
}

/// The one member `name`, a number, and nothing else.
fn only(body: &[u8], name: &str) -> Option<u64> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let object = value.as_object()?;
    (object.len() == 1).then(|| object.get(name)?.as_u64())?
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

fn order(served: &wallet_watch::Served) -> Value {
    match &served.lift {
        None => json!({ "statement": served.statement }),
        Some(lift) => {
            let [first, second] = &lift.signers;
            json!({
                "statement": served.statement,
                "of": lift.of,
                "first": first.0,
                "firstSignature": hex(&first.1),
                "second": second.0,
                "secondSignature": hex(&second.1),
            })
        }
    }
}

fn answer(status: u16, body: &Value) -> hyper::Response<Full<Bytes>> {
    let mut answer = hyper::Response::new(Full::new(Bytes::from(body.to_string())));
    *answer.status_mut() = hyper::StatusCode::from_u16(status).unwrap_or_default();
    answer
}

impl<A, S, U> Served<Arc<wallet_watch::Watch<A, S, U>>>
where
    A: wallet_verify::Archive,
    S: wallet_verify::roots::Signer,
    U: wallet_watch::Unseal,
{
    async fn take(&self, part: &str, path: &str, body: &[u8]) -> Option<Value> {
        match path {
            "/wallet.watch.v1.Orders/Orders" => {
                let after = only(body, "after")?;
                let (last, orders) = self.0.orders_for(after, part).await.ok()?;
                let orders: Vec<Value> = orders.iter().map(order).collect();
                Some(json!({ "last": last, "orders": orders }))
            }
            "/wallet.watch.v1.Orders/Confirm" => {
                // Confirmed for the part of the certificate, never for a named one.
                let name = part.split_once("://")?.1.split_once('/')?.1;
                self.0.confirm(only(body, "n")?, name).await.ok()?;
                Some(json!({}))
            }
            _ => None,
        }
    }

    async fn request(
        &self,
        part: &str,
        request: hyper::Request<Incoming>,
    ) -> hyper::Response<Full<Bytes>> {
        let path = request.uri().path().to_owned();
        let post = request.method() == hyper::Method::POST;
        let body = Limited::new(request.into_body(), MOST_BODY).collect().await;
        let taken = match body {
            Ok(body) if post => self.take(part, &path, &body.to_bytes()).await,
            _ => None,
        };
        match taken {
            Some(value) => answer(200, &value),
            None => answer(400, &json!({})),
        }
    }
}

impl Server {
    pub(crate) async fn bind(
        at: SocketAddr,
        certificates: PathBuf,
        prefix: String,
    ) -> Option<Self> {
        config(&certificates)?;
        let listener = TcpListener::bind(at).await.ok()?;
        Some(Self {
            listener,
            certificates,
            prefix,
        })
    }

    pub(crate) async fn serve<A, S, U>(self, served: Arc<Served<Arc<wallet_watch::Watch<A, S, U>>>>)
    where
        A: wallet_verify::Archive + Send + Sync + 'static,
        S: wallet_verify::roots::Signer + Send + Sync + 'static,
        U: wallet_watch::Unseal + Send + Sync + 'static,
    {
        let slots = Arc::new(Semaphore::new(MOST_CONNECTIONS));
        loop {
            let Ok(slot) = slots.clone().acquire_owned().await else {
                return;
            };
            let Ok((socket, _)) = self.listener.accept().await else {
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            };
            // Read at every connection, so that an exchange of certificates needs no pause.
            let Some(tls) = config(&self.certificates) else {
                continue;
            };
            let (folder, prefix) = (self.certificates.clone(), self.prefix.clone());
            let served = served.clone();
            #[expect(
                clippy::disallowed_methods,
                reason = "one bounded task for one connection"
            )]
            tokio::spawn(async move {
                let _slot = slot;
                let accept = TlsAcceptor::from(Arc::new(tls)).accept(socket);
                let Ok(Ok(stream)) = tokio::time::timeout(TIME, accept).await else {
                    return;
                };
                let certificates = stream.get_ref().1.peer_certificates();
                let caller = certificates.and_then(|all| part(all.first()?, &folder, &prefix));
                let Some(caller) = caller else {
                    return;
                };
                let service = hyper::service::service_fn(move |request| {
                    let (served, caller) = (served.clone(), caller.clone());
                    async move {
                        Ok::<_, std::convert::Infallible>(served.request(&caller, request).await)
                    }
                });
                let connection = hyper::server::conn::http1::Builder::new()
                    .timer(TokioTimer::new())
                    .header_read_timeout(TIME)
                    .serve_connection(TokioIo::new(stream), service);
                tokio::time::timeout(TIME, connection).await.ok();
            });
        }
    }
}
