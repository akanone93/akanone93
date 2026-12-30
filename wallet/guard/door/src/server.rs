// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Accepting, limiting and answering. Nothing of a request is read before the certificate names a
//! part that the table lets call the operation.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use http_body_util::{BodyExt as _, Full, Limited};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::{Method, Request, Response, StatusCode, header};
use hyper_util::rt::{TokioIo, TokioTimer};
use rustls::pki_types::UnixTime;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, watch};
use tokio_rustls::TlsAcceptor;

use crate::Fault;
use crate::json::{self, Fields, Value};
use crate::tls::{Files, MOST_AGE, Peer};

/// What a program serves.
pub trait Door: Send + Sync + 'static {
    /// The path before an operation, such as `/wallet.v1.PinService/`.
    fn service(&self) -> &'static str;
    /// Each operation with the parts that may call it.
    fn table(&self) -> &'static [(&'static str, &'static [&'static str])];
    /// The identity of a part, `spiffe://<cell>.<environment>/<part>`.
    fn identity(&self, part: &str) -> String;
    /// One operation for a caller that the table lets call it; `key` is the header `wallet-key`.
    fn call(
        &self,
        operation: &'static str,
        caller: &str,
        key: Option<&str>,
        request: Fields,
    ) -> impl Future<Output = Result<Value, Fault>> + Send;
    /// Whether the dependencies answer.
    fn ready(&self) -> impl Future<Output = bool> + Send;
}

/// The bounds of the door.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Connections at the same time.
    pub connections: usize,
    /// Bytes of a request.
    pub request: usize,
    /// The longest time of a handshake, of the headers and of one request.
    pub time: Duration,
    /// The time for running work at a stop (`server.shutdownGrace`).
    pub grace: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connections: 256,
            request: 1 << 20,
            time: Duration::from_secs(10),
            grace: Duration::from_secs(30),
        }
    }
}

/// Ends when the program is told to stop.
pub async fn stop_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let heard = (
        signal(SignalKind::terminate()),
        signal(SignalKind::interrupt()),
    );
    // A program that cannot hear a stop does not serve.
    if let (Ok(mut term), Ok(mut int)) = heard {
        tokio::select! {
            _ = term.recv() => {}
            _ = int.recv() => {}
        }
    }
}

fn callers<D: Door>(door: &D, name: &str, operation: Option<&str>) -> Option<&'static str> {
    let mut table = door.table().iter();
    let admitted = |parts: &[&str]| parts.iter().any(|part| door.identity(part) == name);
    table
        .find(|(one, parts)| operation.is_none_or(|op| op == *one) && admitted(parts))
        .map(|(one, _)| *one)
}

fn answer(status: u16, body: String) -> Response<Full<Bytes>> {
    let mut answer = Response::new(Full::new(Bytes::from(body)));
    *answer.status_mut() =
        StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let json = header::HeaderValue::from_static("application/json");
    answer.headers_mut().insert(header::CONTENT_TYPE, json);
    answer
}

async fn request<D: Door>(
    door: &D,
    peer: &Peer,
    limits: Limits,
    request: Request<Incoming>,
) -> Result<Value, Fault> {
    let path = request.uri().path();
    let name = path
        .strip_prefix(door.service())
        .ok_or_else(Fault::unknown)?;
    let mut table = door.table().iter();
    let (operation, _) = *table.find(|one| one.0 == name).ok_or_else(Fault::unknown)?;
    if callers(door, &peer.name, Some(operation)).is_none() {
        return Err(Fault::not_allowed());
    }
    let kind = request.headers().get(header::CONTENT_TYPE);
    if request.method() != Method::POST || kind.is_none_or(|k| k != "application/json") {
        return Err(Fault::invalid());
    }
    let key = request.headers().get("wallet-key");
    let key = key.and_then(|key| key.to_str().ok()).map(str::to_owned);
    let body = Limited::new(request.into_body(), limits.request);
    let body = body.collect().await.map_err(|_| Fault::invalid())?;
    let body = json::read(&body.to_bytes()).ok_or_else(Fault::invalid)?;
    let request = Fields::of(body)?;
    door.call(operation, &peer.name, key.as_deref(), request)
        .await
}

async fn respond<D: Door>(
    door: Arc<D>,
    peer: Peer,
    limits: Limits,
    wire: Request<Incoming>,
) -> Result<Response<Full<Bytes>>, Infallible> {
    let work = request(door.as_ref(), &peer, limits, wire);
    let done = tokio::time::timeout(limits.time, work).await;
    let done = done.unwrap_or_else(|_| Err(Fault::unavailable()));
    Ok(match done {
        Ok(value) => answer(200, value.write()),
        Err(fault) => {
            let mut members = vec![
                ("code".to_owned(), Value::text(fault.kind)),
                ("message".to_owned(), Value::text(fault.code)),
            ];
            let extra = fault.extra.into_iter();
            members.extend(extra.map(|(name, value)| (name.to_owned(), value)));
            answer(fault.status, Value::Object(members).write())
        }
    })
}

async fn connection<D: Door>(
    door: Arc<D>,
    files: Files,
    tls: TlsAcceptor,
    limits: Limits,
    socket: TcpStream,
    mut stop: watch::Receiver<bool>,
) {
    let Ok(Ok(stream)) = tokio::time::timeout(limits.time, tls.accept(socket)).await else {
        return;
    };
    let chain = stream.get_ref().1.peer_certificates().unwrap_or(&[]);
    let Some((end, rest)) = chain.split_first() else {
        return;
    };
    let usage = webpki::KeyUsage::client_auth();
    let Some(peer) = files.peer(end, rest, usage, UnixTime::now()) else {
        return;
    };
    // The connection ends with the certificate.
    #[expect(
        clippy::disallowed_methods,
        reason = "certificates are of the machine's clock"
    )]
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now
        .ok()
        .and_then(|passed| i64::try_from(passed.as_secs()).ok());
    let left = now.and_then(|now| peer.until.checked_sub(now));
    let left = left.and_then(|left| u64::try_from(left).ok()).unwrap_or(0);
    let age = Duration::from_secs(left).min(MOST_AGE);
    let service =
        hyper::service::service_fn(move |wire| respond(door.clone(), peer.clone(), limits, wire));
    let mut builder = http1::Builder::new();
    builder
        .timer(TokioTimer::new())
        .header_read_timeout(limits.time);
    let mut served = std::pin::pin!(builder.serve_connection(TokioIo::new(stream), service));
    tokio::select! {
        _ = served.as_mut() => return,
        _ = stop.wait_for(|stop| *stop) => {}
        () = tokio::time::sleep(age) => {}
    }
    served.as_mut().graceful_shutdown();
    drop(served.await);
}

/// `livez` and `readyz`, one request at a time, only for the own machine (`ARC-043`).
async fn health<D: Door>(door: Arc<D>, listener: TcpListener, stopping: Arc<AtomicBool>) {
    while let Ok((socket, from)) = listener.accept().await {
        if !from.ip().is_loopback() {
            continue;
        }
        let (door, stopping) = (door.clone(), stopping.clone());
        let service = hyper::service::service_fn(move |wire: Request<Incoming>| {
            let (door, stopping) = (door.clone(), stopping.clone());
            async move {
                let status = match wire.uri().path() {
                    "/livez" => 200,
                    "/readyz" if !stopping.load(Ordering::SeqCst) && door.ready().await => 200,
                    "/readyz" => 503,
                    _ => 404,
                };
                Ok::<_, Infallible>(answer(status, String::new()))
            }
        });
        let mut builder = http1::Builder::new();
        builder.timer(TokioTimer::new()).keep_alive(false);
        let served = builder.serve_connection(TokioIo::new(socket), service);
        drop(tokio::time::timeout(Duration::from_secs(5), served).await);
    }
}

/// Serves until `stop` ends, then refuses new work and lets running work end within the grace.
///
/// # Errors
/// If TLS cannot be set up, or the health address is not one of this machine alone.
pub async fn serve<D: Door>(
    door: Arc<D>,
    files: Files,
    listener: TcpListener,
    local: TcpListener,
    limits: Limits,
    stop: impl Future<Output = ()>,
) -> Result<(), String> {
    if !local
        .local_addr()
        .is_ok_and(|a: SocketAddr| a.ip().is_loopback())
    {
        return Err("the health address must be on this machine".to_owned());
    }
    let admits = {
        let door = door.clone();
        Arc::new(move |name: &str| callers(door.as_ref(), name, None).is_some())
    };
    let config = files.server(admits).map_err(|_| "TLS cannot be set up")?;
    let tls = TlsAcceptor::from(Arc::new(config));
    let stopping = Arc::new(AtomicBool::new(false));
    let mut beside = tokio::task::JoinSet::new();
    beside.spawn(health(door.clone(), local, stopping.clone()));
    let (tell, told) = watch::channel(false);
    let places = Arc::new(Semaphore::new(limits.connections));
    let mut running = tokio::task::JoinSet::new();
    let mut stop = std::pin::pin!(stop);
    loop {
        let accepted = tokio::select! {
            () = stop.as_mut() => break,
            accepted = listener.accept() => accepted,
            Some(_) = running.join_next() => continue,
        };
        let Ok((socket, _)) = accepted else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        let Ok(place) = places.clone().try_acquire_owned() else {
            continue;
        };
        let work = connection(
            door.clone(),
            files.clone(),
            tls.clone(),
            limits,
            socket,
            told.clone(),
        );
        running.spawn(async move {
            work.await;
            drop(place);
        });
    }
    drop(listener);
    stopping.store(true, Ordering::SeqCst);
    tell.send_replace(true);
    let ended = async { while running.join_next().await.is_some() {} };
    drop(tokio::time::timeout(limits.grace, ended).await);
    running.shutdown().await;
    beside.shutdown().await;
    Ok(())
}
