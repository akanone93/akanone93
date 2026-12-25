// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The interface of one module over TLS between parts: `ConnectRPC`, unary, JSON. A module is
//! served through its [`Door`]; nothing of the transport is written for it.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use connectrpc::dispatcher::{
    Dispatcher, MethodDescriptor, RequestStream, StreamingResult, UnaryResult,
    unimplemented_streaming, unimplemented_unary,
};
use connectrpc::{
    CodecFormat, ConnectError, ConnectRpcService, EncodedBody, ErrorCode, Limits, Payload,
    RequestContext, Response,
};
use hyper::server::conn::http1;
use hyper_util::rt::{TokioIo, TokioTimer};
use kit_contract::{Call, Door, Module, Operation};
use kit_errors::{Class, GeneralError};
use kit_ids::{Instant, Random};
use kit_request::{Home, Peer, deadline};
use kit_telemetry::{Sink, Step, Trace};
use rustls::pki_types::CertificateDer;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinSet;
use tokio_rustls::TlsAcceptor;
use tower::Service as _;

use crate::tls::{CertificateSource, Time, caller};

/// The most bytes of one request.
pub const MOST_REQUEST: usize = 1 << 20;
/// The most connections at a time.
const MOST_CONNECTIONS: usize = 256;
const HANDSHAKE: Duration = Duration::from_secs(5);
const HEADERS: Duration = Duration::from_secs(10);
const DEFAULT_TIME: Duration = Duration::from_secs(10);

/// One call as the records tell it.
#[derive(Clone, Copy, Debug)]
pub struct Told {
    /// The operation; nothing for a refused connection.
    pub operation: Option<&'static Operation>,
    /// The module that called, once it is checked.
    pub module: Option<Module>,
    /// Why it was refused; nothing for an answer.
    pub refused: Option<Class>,
}

/// Where the records of calls and refusals go (`PRF-012`).
pub trait Audit: Send + Sync + 'static {
    /// Writes the record; false if it could not be written.
    fn record(&self, told: Told) -> impl Future<Output = bool> + Send;
}

/// What one program serves.
pub struct Served<D, A> {
    /// The cell, environment and program.
    pub home: Home,
    /// The full name of the service, such as `wallet.v1.ConfigService`.
    pub service: &'static str,
    /// The module.
    pub door: D,
    /// The records.
    pub audit: A,
    /// The certificates.
    pub source: Arc<dyn CertificateSource>,
    /// The clock.
    pub time: Time,
    /// The random source.
    pub random: Arc<dyn Random>,
    /// The traces.
    pub sink: Arc<dyn Sink>,
}

/// The certificate of the other side of one connection.
#[derive(Clone)]
struct Other(Arc<Vec<CertificateDer<'static>>>);

struct Rpc<D, A>(Arc<Served<D, A>>);

impl<D, A> Clone for Rpc<D, A> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

fn error(code: &str, message: &str) -> ConnectError {
    let code = code.parse().unwrap_or(ErrorCode::Internal);
    ConnectError::new(code, message.to_owned())
}

fn refusal(class: Class) -> ConnectError {
    error(class.connect(), "")
}

impl<D: Door + 'static, A: Audit> Served<D, A> {
    fn operation(&self, path: &str) -> Option<&'static Operation> {
        let name = path.strip_prefix(self.service)?.strip_prefix('/')?;
        let mut all = self.door.operations().iter();
        all.find(|operation| operation.name == name)
    }

    /// The peer of this call, checked again with the certificates of now: one that ended or was
    /// withdrawn is refused on a connection that is open already.
    fn peer(&self, other: &Other, now: Instant) -> Option<Peer> {
        let (first, rest) = other.0.split_first()?;
        caller(self.source.as_ref(), first, rest, self.home, now).map(|(peer, _)| peer)
    }

    /// The call of a module: its name counts only with the program of the certificate.
    fn call(&self, ctx: &RequestContext) -> Result<(Module, Call), GeneralError> {
        let header = |name: &str| ctx.headers().get(name).and_then(|v| v.to_str().ok());
        let refused = GeneralError::NotAllowed;
        let now = self.time.now();
        let other: &Other = ctx.extensions().get().ok_or(refused)?;
        let peer = self.peer(other, now).ok_or(refused)?;
        let claimed = header("wallet-module").ok_or(refused)?;
        let mut modules = Module::ALL.iter().copied();
        let module = modules.find(|m| m.name() == claimed).ok_or(refused)?;
        let principal = peer.module(module, header("wallet-purpose").ok_or(refused)?)?;
        let asked = header("connect-timeout-ms").and_then(|v| v.parse().ok());
        let until = deadline(asked.map(Duration::from_millis), DEFAULT_TIME, now);
        Ok((module, Call::new(principal, until)))
    }

    async fn answer(
        self: Arc<Self>,
        operation: &'static Operation,
        ctx: RequestContext,
        request: Bytes,
    ) -> Result<Bytes, ConnectError> {
        let started = self.time.now();
        let told = |module, refused| Told {
            operation: Some(operation),
            module,
            refused,
        };
        let Ok((module, call)) = self.call(&ctx) else {
            let denied = Some(Class::PermissionDenied);
            self.audit.record(told(None, denied)).await;
            return Err(refusal(Class::PermissionDenied));
        };
        let header = ctx.headers().get("wallet-trace");
        let trace = self.trace(&ctx, header.and_then(|v| v.to_str().ok()), started);
        let span = trace.step(self.random.as_ref(), Step::Request(operation), started);
        let id = trace.id().text();
        let door = kit_request::serve(
            &self.door,
            &call,
            operation.name,
            &request,
            MOST_REQUEST,
            &id,
        );
        let left = call
            .deadline()
            .unix_millis()
            .saturating_sub(started.unix_millis());
        let left = Duration::from_millis(u64::try_from(left).unwrap_or(0));
        let reply = tokio::time::timeout(left, door).await;
        let class = reply
            .as_ref()
            .map_or(Some(Class::DeadlineExceeded), |reply| reply.class);
        // Nothing is answered that no record holds.
        if !self.audit.record(told(Some(module), class)).await {
            return Err(refusal(Class::Unavailable));
        }
        span.end(self.time.now(), None, self.sink.as_ref());
        match reply {
            Ok(reply) => match reply.class {
                None => Ok(Bytes::from(reply.body)),
                Some(class) => Err(error(
                    class.connect(),
                    &String::from_utf8_lossy(&reply.body),
                )),
            },
            Err(_) => Err(refusal(Class::DeadlineExceeded)),
        }
    }

    /// The trace of the caller, which is a part of the cell, or a new one.
    fn trace(&self, ctx: &RequestContext, header: Option<&str>, now: Instant) -> Trace {
        let peer = ctx.extensions().get().and_then(|o| self.peer(o, now));
        let given = peer
            .zip(header)
            .and_then(|(peer, header)| Trace::from_part(&peer, header));
        given.unwrap_or_else(|| Trace::at_edge(self.random.as_ref()))
    }
}

impl<D: Door + 'static, A: Audit> Dispatcher for Rpc<D, A> {
    fn lookup(&self, path: &str) -> Option<MethodDescriptor> {
        self.0
            .operation(path)
            .map(|_| MethodDescriptor::unary(false))
    }

    fn call_unary(
        &self,
        path: &str,
        ctx: RequestContext,
        request: Payload,
        format: CodecFormat,
    ) -> UnaryResult {
        let (Some(operation), CodecFormat::Json) = (self.0.operation(path), format) else {
            return unimplemented_unary(path);
        };
        let served = self.0.clone();
        Box::pin(async move {
            let answer = served.answer(operation, ctx, request.encoded()?).await?;
            Ok(Response::new(EncodedBody::from(answer)))
        })
    }

    fn call_server_streaming(
        &self,
        path: &str,
        _: RequestContext,
        _: Bytes,
        _: CodecFormat,
    ) -> StreamingResult {
        unimplemented_streaming(path)
    }

    fn call_client_streaming(
        &self,
        path: &str,
        _: RequestContext,
        _: RequestStream,
        _: CodecFormat,
    ) -> UnaryResult {
        unimplemented_unary(path)
    }

    fn call_bidi_streaming(
        &self,
        path: &str,
        _: RequestContext,
        _: RequestStream,
        _: CodecFormat,
    ) -> StreamingResult {
        unimplemented_streaming(path)
    }
}

/// How a stop ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stopped {
    /// Connections whose work was cut off at the end of the grace time.
    pub cut: usize,
}

async fn connection<D: Door + 'static, A: Audit>(
    rpc: Rpc<D, A>,
    tls: TlsAcceptor,
    socket: TcpStream,
    mut stop: watch::Receiver<bool>,
) {
    let Ok(accepted) = tokio::time::timeout(HANDSHAKE, tls.accept(socket)).await else {
        return;
    };
    let served = rpc.0.clone();
    let Ok(stream) = accepted else {
        let told = Told {
            operation: None,
            module: None,
            refused: Some(Class::Unauthenticated),
        };
        served.audit.record(told).await;
        return;
    };
    let chain = stream.get_ref().1.peer_certificates().unwrap_or(&[]);
    let chain: Vec<_> = chain.iter().map(|c| c.clone().into_owned()).collect();
    let other = Other(Arc::new(chain));
    let limits = Limits::default()
        .with_max_request_body_size(MOST_REQUEST)
        .with_max_message_size(MOST_REQUEST);
    let service = ConnectRpcService::new(rpc).with_limits(limits);
    let service = hyper::service::service_fn(move |mut request| {
        request.extensions_mut().insert(other.clone());
        let mut service = service.clone();
        async move { service.call(request).await }
    });
    let mut builder = http1::Builder::new();
    builder
        .timer(TokioTimer::new())
        .header_read_timeout(HEADERS);
    let mut served = std::pin::pin!(builder.serve_connection(TokioIo::new(stream), service));
    tokio::select! {
        _ = served.as_mut() => return,
        _ = stop.wait_for(|stop| *stop) => {}
    }
    served.as_mut().graceful_shutdown();
    drop(served.await);
}

/// Accepts until `stop` ends, then refuses new work, lets what runs end within `grace` and cuts
/// off the rest (`ARC-041`): a transaction that was not completed is rolled back by the database.
///
/// # Errors
/// If TLS cannot be set up.
pub async fn serve<D: Door + 'static, A: Audit>(
    served: Served<D, A>,
    listener: TcpListener,
    stop: impl Future<Output = ()>,
    grace: Duration,
) -> Result<Stopped, rustls::Error> {
    let config = crate::tls::server(served.source.clone(), served.home, served.time.clone())?;
    let tls = TlsAcceptor::from(Arc::new(config));
    let rpc = Rpc(Arc::new(served));
    let (stopping, stopped) = watch::channel(false);
    let places = Arc::new(Semaphore::new(MOST_CONNECTIONS));
    let mut running = JoinSet::new();
    let mut stop = std::pin::pin!(stop);
    loop {
        let accepted = tokio::select! {
            () = stop.as_mut() => break,
            accepted = listener.accept() => accepted,
            Some(_) = running.join_next() => continue,
        };
        let Ok((socket, _)) = accepted else {
            // Out of descriptors and the like: wait, do not spin.
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        let Ok(place) = places.clone().try_acquire_owned() else {
            continue;
        };
        let work = connection(rpc.clone(), tls.clone(), socket, stopped.clone());
        running.spawn(async move {
            work.await;
            drop(place);
        });
    }
    drop(listener);
    stopping.send_replace(true);
    let ended = async { while running.join_next().await.is_some() {} };
    let cut = match tokio::time::timeout(grace, ended).await {
        Ok(()) => 0,
        Err(_) => running.len(),
    };
    running.shutdown().await;
    Ok(Stopped { cut })
}

/// The address that a listener has.
#[must_use]
pub fn address(listener: &TcpListener) -> Option<SocketAddr> {
    listener.local_addr().ok()
}
