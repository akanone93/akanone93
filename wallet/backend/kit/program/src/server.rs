// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The interface of one module over TLS between parts: `ConnectRPC`, unary, JSON. A module is
//! served through its [`Door`]; nothing of the transport is written for it.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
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
use kit_contract::{Call, Door, Operation};
use kit_db::Deadline;
use kit_errors::{Class, Failure, GeneralError};
use kit_ids::{Instant, Random};
use kit_request::{Home, Passed, Peer, Purposes, Refused};
use kit_telemetry::{Sink, Step, Trace};
use rustls::pki_types::CertificateDer;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, watch};
use tokio::task::JoinSet;
use tokio_rustls::TlsAcceptor;
use tower::Service as _;

use crate::admission::{Admission, DEFAULT_TIME, Denied, Headers, admit};
use crate::ask::{OnWork, PassOn, Question};
use crate::ground::{Asked, Audit, Told};
use crate::inside::{Opened, way};
use crate::news::{self, Intake};
use crate::purposed::Held;
use crate::relay::{self, Relay};
use crate::tls::{CertificateSource, Time, caller};

pub use kit_wire::call::MOST_REQUEST;
/// The most connections at a time.
const MOST_CONNECTIONS: usize = 256;
const HANDSHAKE: Duration = Duration::from_secs(5);
/// The span of which failed handshakes are recorded once, in milliseconds.
const FAILED_SPAN: i64 = 1_000;
const HEADERS: Duration = Duration::from_secs(10);

/// What one program serves.
pub struct Served<F, A> {
    /// The cell, environment and program.
    pub home: Home,
    /// The full name of the service, such as `wallet.v1.ConfigService`.
    pub service: &'static str,
    /// The declarations of the operations.
    pub operations: &'static [Operation],
    /// The interfaces that many modules have and this one too. They are served under the same
    /// service, each operation by its full name.
    pub shared: &'static [&'static [Operation]],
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
    /// The registered purposes (`ARC-088`); without them every call without a person to the
    /// vault is refused.
    pub purposes: Option<Arc<Purposes>>,
    /// Where events go; nothing in a program that takes none.
    pub intake: Option<Arc<Intake>>,
    /// What it hands on to modules behind it; nothing in most programs.
    pub relay: Option<Arc<Relay>>,
}

/// The other side of one connection.
#[derive(Clone)]
enum Other {
    /// Another program, with its certificates.
    Program(Arc<Vec<CertificateDer<'static>>>),
    /// A module of this program. Only a connection from its memory is told as this.
    Itself,
}

fn header<'a>(ctx: &'a RequestContext, name: &str) -> Option<&'a str> {
    ctx.headers().get(name).and_then(|v| v.to_str().ok())
}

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

pub(crate) fn refusal(class: Class) -> ConnectError {
    error(class.connect(), "")
}

impl<D, F, A> Served<F, A>
where
    D: Door + 'static,
    F: Fn(Asked) -> D + Send + Sync + 'static,
    A: Audit,
{
    fn operation(&self, path: &str) -> Option<&'static Operation> {
        let name = path.strip_prefix(self.service);
        let Some(name) = name.and_then(|rest| rest.strip_prefix('/')) else {
            return self.relay.as_ref()?.operation(path);
        };
        let mut all = self.operations.iter();
        let own = all.find(|operation| operation.name == name);
        own.or_else(|| self.beside().find(|operation| operation.full_name == name))
    }

    /// The operations of the shared interfaces.
    fn beside(&self) -> impl Iterator<Item = &'static Operation> {
        self.shared.iter().flat_map(|operations| operations.iter())
    }

    /// The name by which the door knows an operation.
    fn called(&self, operation: &'static Operation) -> &'static str {
        let shared = self.beside().any(|one| std::ptr::eq(one, operation));
        if shared {
            operation.full_name
        } else {
            operation.name
        }
    }

    /// The peer of this call, checked again with the certificates of now: one that ended or was
    /// withdrawn is refused on a connection that is open already.
    fn peer(&self, other: &Other, now: Instant) -> Option<Peer> {
        let chain = match other {
            Other::Program(chain) => chain,
            Other::Itself => return Some(kit_request::admit_itself(self.home)),
        };
        let (first, rest) = chain.split_first()?;
        caller(self.source.as_ref(), first, rest, self.home, now).map(|(peer, _)| peer)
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
                // Nobody of the public has a name, and a record needs one.
                let name = person.unwrap_or_else(|| p.name());
                if name.is_empty() {
                    "public".to_owned()
                } else {
                    name
                }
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
            passed: None,
            used: Arc::default(),
        }
    }

    /// The record of a call that was refused or answered; false if it could not be written.
    async fn written(&self, asked: &Asked, told: Told, passed: Option<&Passed>) -> bool {
        match (passed, told.operation) {
            // A pass that was used before is told as such, with its signal.
            (Some(passed), Some(operation)) if asked.was_used() => {
                let refused = Refused::Used(passed);
                self.audit.refused(asked, operation, refused).await
            }
            _ => self.audit.record(asked, told).await,
        }
    }

    async fn deny(
        &self,
        asked: &Asked,
        operation: &'static Operation,
        denied: Denied,
    ) -> ConnectError {
        let (class, held) = match denied {
            Denied::Call(error) => {
                let class = Failure::from(error).class();
                let told = Told {
                    operation: Some(operation),
                    module: None,
                    refused: Some(class),
                };
                (class, self.audit.record(asked, told).await)
            }
            Denied::Pass(fault) => {
                let class = Failure::from(GeneralError::from(fault)).class();
                let refused = Refused::Pass(fault);
                (class, self.audit.refused(asked, operation, refused).await)
            }
        };
        refusal(if held { class } else { Class::Unavailable })
    }

    /// Who asks, as the headers and the certificate of this call say; a refusal is recorded.
    async fn admitted(
        &self,
        operation: &'static Operation,
        ctx: &RequestContext,
        request: &[u8],
        started: Instant,
    ) -> Result<Admission, ConnectError> {
        let headers = Headers {
            module: header(ctx, "wallet-module"),
            purpose: header(ctx, "wallet-purpose"),
            pass: header(ctx, "wallet-pass"),
            signatures: header(ctx, "wallet-signatures"),
            assertion: header(ctx, "wallet-assertion"),
            key: header(ctx, "wallet-key"),
            timeout: header(ctx, "connect-timeout-ms"),
            network: header(ctx, "wallet-network"),
            approval: header(ctx, "wallet-approval"),
            reason: header(ctx, "wallet-reason"),
        };
        let asked = self.asked(None, request, started);
        let peer = ctx.extensions().get().and_then(|o| self.peer(o, started));
        let admitted = match peer {
            Some(peer) => {
                let audit = &self.audit;
                admit(audit, &asked, operation, peer, headers, request, started).await
            }
            None => Err(Denied::Call(GeneralError::NotAllowed)),
        };
        match admitted {
            Ok(admission) => self.obeying(&asked, operation, admission).await,
            Err(denied) => Err(self.deny(&asked, operation, denied).await),
        }
    }

    /// Whether its own module carries an operation out.
    fn owns(&self, operation: &'static Operation) -> bool {
        let mut all = self.operations.iter().chain(self.beside());
        all.any(|one| std::ptr::eq(one, operation))
    }

    /// Hands a checked call of a person on with everything that came beside the pass.
    async fn handed_on(
        &self,
        relay: &Relay,
        operation: &'static Operation,
        call: &Call,
        ctx: &RequestContext,
        request: &[u8],
        started: Instant,
    ) -> Result<Vec<u8>, relay::Refused> {
        // Only a pass is handed on, never the word of a program.
        let none = || (Class::PermissionDenied, Vec::new());
        let pass = header(ctx, "wallet-pass").ok_or_else(none)?;
        let beside = [
            "wallet-signatures",
            "wallet-assertion",
            "wallet-approval",
            "wallet-reason",
        ];
        let beside = beside.into_iter();
        let headers: Vec<(&'static str, &str)> = beside
            .filter_map(|name| Some((name, header(ctx, name)?)))
            .collect();
        let left = call.deadline().unix_millis();
        let left = left.saturating_sub(started.unix_millis());
        let question = Question {
            purpose: operation.full_name,
            key: call.key(),
            pass: Some(PassOn {
                pass,
                operation: operation.full_name,
            }),
            time: Duration::from_millis(u64::try_from(left).unwrap_or(0)),
        };
        relay.hand_on(operation, question, &headers, request).await
    }

    async fn answer(
        self: Arc<Self>,
        operation: &'static Operation,
        ctx: RequestContext,
        request: Bytes,
    ) -> Result<Bytes, ConnectError> {
        let started = self.time.now();
        let admission = self.admitted(operation, &ctx, &request, started).await?;
        let Admission {
            module,
            call,
            passed,
            follows,
        } = admission;
        let trace = self.trace(&ctx, header(&ctx, "wallet-trace"), started);
        let span = trace.step(self.random.as_ref(), Step::Request(operation), started);
        let id = trace.id().text();
        let mut asked = self.asked(Some(&call), &request, started);
        asked.passed.clone_from(&passed);
        // What a follower gets is signed for every part; no purpose cuts it.
        let held = if follows {
            Held::Free
        } else {
            let passed = passed.is_some();
            self.holding(&asked, operation, &call, passed, started)
                .await?
        };
        if let Some(relay) = self.relay.as_ref().filter(|_| !self.owns(operation)) {
            let answer = self.handed_on(relay, operation, &call, &ctx, &request, started);
            let answer = answer.await;
            let told = Told {
                operation: Some(operation),
                module,
                refused: answer.as_ref().err().map(|(class, _)| *class),
            };
            if !self.written(&asked, told, passed.as_deref()).await {
                return Err(refusal(Class::Unavailable));
            }
            span.end(self.time.now(), None, self.sink.as_ref());
            return match answer {
                Ok(body) => self.held_to(&asked, operation, &call, &held, body).await,
                Err((class, body)) => Err(error(class.connect(), &String::from_utf8_lossy(&body))),
            };
        }
        let door = (self.door)(asked.clone());
        let name = self.called(operation);
        let work = kit_request::serve(&door, &call, name, &request, MOST_REQUEST, &id);
        let left = call
            .deadline()
            .unix_millis()
            .saturating_sub(started.unix_millis());
        let left = Duration::from_millis(u64::try_from(left).unwrap_or(0));
        // What the module asks of others for this request says for whom (`ARC-087`).
        let work = async {
            match header(&ctx, "wallet-pass").zip(passed.as_deref()) {
                Some((pass, checked)) => {
                    let named = OnWork::passed(checked.operation(), pass, checked.party());
                    let named = named.confirmed(operation.confirmation, &request);
                    let signed = header(&ctx, "wallet-signatures");
                    let named = named.signed(signed, header(&ctx, "wallet-reason"));
                    named.during(work).await
                }
                None => OnWork::purpose(operation.full_name).during(work).await,
            }
        };
        let reply = tokio::time::timeout(left, work).await;
        let class = reply
            .as_ref()
            .map_or(Some(Class::DeadlineExceeded), |reply| reply.class);
        // Nothing is answered that no record holds. The record of a change is in its
        // transaction already.
        let told = Told {
            operation: Some(operation),
            module,
            refused: class,
        };
        // A part asks the lists every second: their refusals are recorded, the answers not.
        let recorded = class.is_none() && (follows || door.records_itself(operation));
        if !recorded && !self.written(&asked, told, passed.as_deref()).await {
            return Err(refusal(Class::Unavailable));
        }
        span.end(self.time.now(), None, self.sink.as_ref());
        match reply {
            Ok(reply) => match reply.class {
                None => {
                    self.held_to(&asked, operation, &call, &held, reply.body)
                        .await
                }
                Some(class) => Err(error(
                    class.connect(),
                    &String::from_utf8_lossy(&reply.body),
                )),
            },
            Err(_) => Err(refusal(Class::DeadlineExceeded)),
        }
    }

    /// Takes one event of another program, or the time up to which all have arrived. Whoever may
    /// not send it learns nothing but that.
    async fn news(
        self: Arc<Self>,
        up_to: bool,
        ctx: RequestContext,
        body: Bytes,
    ) -> Result<Bytes, ConnectError> {
        let started = self.time.now();
        let asked = self.asked(None, &body, started);
        let peer = ctx.extensions().get().and_then(|o| self.peer(o, started));
        let intake = self.intake.as_ref();
        let said = intake.zip(peer).and_then(|(intake, peer)| {
            if up_to {
                intake.heard(&peer, &body).map(Said::UpTo)
            } else {
                intake.read(&peer, &body).map(Said::News)
            }
        });
        let (Some(intake), Some(said)) = (intake, said) else {
            let told = Told {
                operation: None,
                module: None,
                refused: Some(Class::PermissionDenied),
            };
            self.audit.record(&asked, told).await;
            return Err(refusal(Class::PermissionDenied));
        };
        let given = header(&ctx, "connect-timeout-ms").and_then(|text| text.parse().ok());
        let time = given.map_or(DEFAULT_TIME, Duration::from_millis);
        let taken = match said {
            Said::News(news) => intake.take(&news, asked.hash, time).await,
            Said::UpTo(said) => {
                let trace = kit_db::Trace::new(asked.trace);
                intake.complete(said, (trace, asked.hash), time).await
            }
        };
        if taken {
            return Ok(Bytes::from_static(b"{}"));
        }
        Err(refusal(Class::Unavailable))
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

/// What another program says about its events.
enum Said {
    News(kit_events::News),
    UpTo((kit_contract::Module, Instant)),
}

impl<D, F, A> Dispatcher for Rpc<F, A>
where
    D: Door + 'static,
    F: Fn(Asked) -> D + Send + Sync + 'static,
    A: Audit,
{
    fn lookup(&self, path: &str) -> Option<MethodDescriptor> {
        let event = [news::PATH, news::UP_TO].contains(&path) && self.0.intake.is_some();
        (event || self.0.operation(path).is_some()).then(|| MethodDescriptor::unary(false))
    }

    fn call_unary(
        &self,
        path: &str,
        ctx: RequestContext,
        request: Payload,
        format: CodecFormat,
    ) -> UnaryResult {
        let event = [news::PATH, news::UP_TO].contains(&path) && self.0.intake.is_some();
        if event && matches!(format, CodecFormat::Json) {
            let (served, up_to) = (self.0.clone(), path == news::UP_TO);
            return Box::pin(async move {
                let answer = served.news(up_to, ctx, request.encoded()?).await?;
                Ok(Response::new(EncodedBody::from(answer)))
            });
        }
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
    failed: Arc<AtomicI64>,
    socket: TcpStream,
    stop: watch::Receiver<bool>,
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
        // A flood of failed handshakes writes one record for each span of time.
        let now = served.time.now().unix_millis();
        let due = |last: i64| (now.saturating_sub(last) >= FAILED_SPAN).then_some(now);
        if failed
            .try_update(Ordering::SeqCst, Ordering::SeqCst, due)
            .is_err()
        {
            return;
        }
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
    exchange(rpc, stream, Other::Program(Arc::new(chain)), stop).await;
}

/// Answers the requests of one connection until it ends or the program stops.
async fn exchange<D, F, A, S>(
    rpc: Rpc<F, A>,
    stream: S,
    other: Other,
    mut stop: watch::Receiver<bool>,
) where
    D: Door + 'static,
    F: Fn(Asked) -> D + Send + Sync + 'static,
    A: Audit,
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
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
    let (_nobody, opened) = way();
    serve_beside(served, listener, opened, stop, grace).await
}

/// [`serve`] also for the other modules of this program, which come through `opened`.
///
/// # Errors
/// As [`serve`].
pub async fn serve_beside<D, F, A>(
    served: Served<F, A>,
    listener: TcpListener,
    mut opened: Opened,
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
    let told = Arc::new(AtomicI64::new(0));
    loop {
        let accepted = tokio::select! {
            () = stop.as_mut() => break,
            accepted = listener.accept() => accepted,
            stream = opened.next() => {
                // How many come is limited where they are sent.
                let (rpc, stopped) = (rpc.clone(), stopped.clone());
                running.spawn(exchange(rpc, stream, Other::Itself, stopped));
                continue;
            }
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
        let (rpc, tls, told) = (rpc.clone(), tls.clone(), told.clone());
        let work = connection(rpc, tls, told, socket, stopped.clone());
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
#[path = "server_held.rs"]
mod held;
