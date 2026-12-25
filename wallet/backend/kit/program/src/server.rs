// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The interface of one module over TLS between parts: `ConnectRPC`, unary, JSON. A module is
//! served through its [`Door`]; nothing of the transport is written for it.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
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
use kit_contract::{Call, Door, Module, Operation, UuidText};
use kit_db::Deadline;
use kit_errors::{Class, Failure, GeneralError};
use kit_ids::{Instant, Random};
use kit_request::{Home, Peer, deadline};
use kit_telemetry::{Sink, Step, Trace};
use rustls::pki_types::CertificateDer;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinSet;
use tokio_rustls::TlsAcceptor;
use tower::Service as _;

use crate::ground::{Asked, Audit, Told};
use crate::tls::{CertificateSource, Time, caller};

/// The most bytes of one request.
pub const MOST_REQUEST: usize = 1 << 20;
/// The most connections at a time.
const MOST_CONNECTIONS: usize = 256;
const HANDSHAKE: Duration = Duration::from_secs(5);
const HEADERS: Duration = Duration::from_secs(10);
const DEFAULT_TIME: Duration = Duration::from_secs(10);

/// What one program serves.
pub struct Served<F, A> {
    /// The cell, environment and program.
    pub home: Home,
    /// The full name of the service, such as `wallet.v1.ConfigService`.
    pub service: &'static str,
    /// The declarations of the operations.
    pub operations: &'static [Operation],
    /// Makes the door of one call.
    pub door: F,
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

struct Rpc<F, A>(Arc<Served<F, A>>);

impl<F, A> Clone for Rpc<F, A> {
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

impl<D, F, A> Served<F, A>
where
    D: Door + 'static,
    F: Fn(Asked) -> D + Send + Sync + 'static,
    A: Audit,
{
    fn operation(&self, path: &str) -> Option<&'static Operation> {
        let name = path.strip_prefix(self.service)?.strip_prefix('/')?;
        let mut all = self.operations.iter();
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
        let mut call = Call::new(principal, until);
        if let Some(key) = header("wallet-key") {
            let invalid = GeneralError::InvalidRequest {
                field: "idempotency_key",
            };
            call = call.with_key(UuidText::parse(key).map_err(|_| invalid)?);
        }
        Ok((module, call))
    }

    /// The request as causes, repeats and records know it. The content counts with who asks,
    /// so that nobody gets the answer to the request of another under the same key.
    fn asked(&self, call: Option<&Call>, request: &[u8], started: Instant) -> Asked {
        let principal = call.map(Call::principal);
        let name = principal.map_or_else(
            || "program".to_owned(),
            |p| {
                let person = p.party().map(|id| id.to_string());
                let person = person.or_else(|| p.staff_id().map(|id| id.to_string()));
                person.unwrap_or_else(|| p.name())
            },
        );
        let scope = principal.map_or_else(String::new, |p| {
            format!(
                "{} {} {:?}\0",
                p.caller().word(),
                p.name(),
                p.calling_module()
            )
        });
        let mut hash = [0; 32];
        let content = [scope.as_bytes(), request].concat();
        hash.copy_from_slice(digest(&SHA256, &content).as_ref());
        let mut trace = [0; 16];
        self.random.fill(&mut trace);
        let left = call.map_or(DEFAULT_TIME, |call| {
            let left = call.deadline().unix_millis();
            let left = left.saturating_sub(started.unix_millis());
            Duration::from_millis(u64::try_from(left).unwrap_or(0))
        });
        Asked {
            principal: name,
            hash,
            trace,
            deadline: Deadline::after(left),
        }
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
        let (module, call) = match self.call(&ctx) {
            Ok(found) => found,
            Err(refused) => {
                let class = Failure::from(refused).class();
                let asked = self.asked(None, &request, started);
                self.audit.record(&asked, told(None, Some(class))).await;
                return Err(refusal(class));
            }
        };
        let header = ctx.headers().get("wallet-trace");
        let trace = self.trace(&ctx, header.and_then(|v| v.to_str().ok()), started);
        let span = trace.step(self.random.as_ref(), Step::Request(operation), started);
        let id = trace.id().text();
        let asked = self.asked(Some(&call), &request, started);
        let door = (self.door)(asked.clone());
        let work = kit_request::serve(&door, &call, operation.name, &request, MOST_REQUEST, &id);
        let left = call
            .deadline()
            .unix_millis()
            .saturating_sub(started.unix_millis());
        let left = Duration::from_millis(u64::try_from(left).unwrap_or(0));
        let reply = tokio::time::timeout(left, work).await;
        let class = reply
            .as_ref()
            .map_or(Some(Class::DeadlineExceeded), |reply| reply.class);
        // Nothing is answered that no record holds. The record of a change is in its
        // transaction already.
        let held = class.is_none() && door.records_itself(operation);
        if !held && !self.audit.record(&asked, told(Some(module), class)).await {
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

impl<D, F, A> Dispatcher for Rpc<F, A>
where
    D: Door + 'static,
    F: Fn(Asked) -> D + Send + Sync + 'static,
    A: Audit,
{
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

async fn connection<D, F, A>(
    rpc: Rpc<F, A>,
    tls: TlsAcceptor,
    socket: TcpStream,
    mut stop: watch::Receiver<bool>,
) where
    D: Door + 'static,
    F: Fn(Asked) -> D + Send + Sync + 'static,
    A: Audit,
{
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
        let asked = served.asked(None, &[], served.time.now());
        served.audit.record(&asked, told).await;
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
pub async fn serve<D, F, A>(
    served: Served<F, A>,
    listener: TcpListener,
    stop: impl Future<Output = ()>,
    grace: Duration,
) -> Result<Stopped, rustls::Error>
where
    D: Door + 'static,
    F: Fn(Asked) -> D + Send + Sync + 'static,
    A: Audit,
{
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
