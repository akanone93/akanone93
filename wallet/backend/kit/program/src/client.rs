// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A call to another part: TLS 1.3 with the certificate of now on both sides, one connection
//! for one call, so that an exchanged or withdrawn certificate counts at the next one.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{BodyExt as _, Full, Limited};
use hyper_util::rt::TokioIo;
use kit_contract::Module;
use kit_flow::{Boundaries, Boundary, Moment};
use kit_request::{Home, Part};
use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

use crate::inside::Inside;
use crate::server::MOST_REQUEST;
use crate::tls::{CertificateSource, Time};

/// The program that is called.
#[derive(Clone)]
pub struct Target {
    /// Its name in the cell.
    pub part: Part,
    /// Where it listens.
    pub address: SocketAddr,
    /// The full name of its service.
    pub service: &'static str,
    /// Where the caller can stop; a test is told of each place (`VER-050`).
    pub boundaries: Boundaries,
}

/// One request.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    /// The name of the operation without the package.
    pub operation: &'a str,
    /// The module that calls; nothing for a program of the edge that brings a person.
    pub module: Option<Module>,
    /// The operation of that module for which it calls.
    pub purpose: &'a str,
    /// The request as JSON.
    pub body: &'a [u8],
    /// The longest time.
    pub time: Duration,
    /// Further headers, such as `wallet-pass` and `wallet-key`.
    pub headers: &'a [(&'a str, &'a str)],
}

/// The status and the body of an answer.
#[derive(Debug, PartialEq, Eq)]
pub struct Answer {
    /// The status of HTTP.
    pub status: u16,
    /// The answer or the error as JSON.
    pub body: Vec<u8>,
}

/// Why there is no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CallFault {
    /// Nothing was sent.
    #[error("the call was not sent")]
    NotSent,
    /// The call was sent; whether it took effect is unknown.
    #[error("the result of the call is unknown")]
    Unknown,
}

/// Sends one request to a module of this program. The part and the address of the target do not
/// count.
///
/// # Errors
/// See [`CallFault`].
pub async fn call_inside(
    inside: &Inside,
    target: &Target,
    request: Request<'_>,
) -> Result<Answer, CallFault> {
    let connect = async {
        target.boundaries.step_boundary(reach("connect"));
        inside.connect().ok_or(CallFault::NotSent)
    };
    exchange(connect, target, request).await
}

fn reach(step: &'static str) -> Boundary {
    Boundary::new("program.Call", step, Moment::BeforeSending)
}

/// Sends one request.
///
/// # Errors
/// See [`CallFault`].
pub async fn call(
    source: Arc<dyn CertificateSource>,
    home: Home,
    target: &Target,
    request: Request<'_>,
    time: Time,
) -> Result<Answer, CallFault> {
    let not_sent = |_| CallFault::NotSent;
    let config =
        crate::tls::client(source, home, target.part, time).map_err(|_| CallFault::NotSent)?;
    let connect = async {
        target.boundaries.step_boundary(reach("connect"));
        let socket = TcpStream::connect(target.address).await.map_err(not_sent)?;
        // The name is that of the certificate, checked by the verifier; this one is not sent.
        let name = ServerName::from(target.address.ip());
        let tls = TlsConnector::from(Arc::new(config));
        tls.connect(name, socket).await.map_err(not_sent)
    };
    exchange(connect, target, request).await
}

/// Sends the request over the connection that `connect` makes and waits for the answer.
async fn exchange<S>(
    connect: impl Future<Output = Result<S, CallFault>>,
    target: &Target,
    request: Request<'_>,
) -> Result<Answer, CallFault>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let whole = async {
        let stream = TokioIo::new(connect.await?);
        let (mut sender, connection) = hyper::client::conn::http1::handshake(stream)
            .await
            .map_err(|_| CallFault::NotSent)?;
        let mut wire = hyper::Request::post(format!("/{}/{}", target.service, request.operation))
            .header("host", target.address.to_string())
            .header("content-type", "application/json")
            .header("connect-protocol-version", "1")
            .header("connect-timeout-ms", request.time.as_millis().to_string());
        if let Some(module) = request.module {
            wire = wire
                .header("wallet-module", module.name())
                .header("wallet-purpose", request.purpose);
        }
        for (name, value) in request.headers {
            wire = wire.header(*name, *value);
        }
        let wire = wire
            .body(Full::new(Bytes::copy_from_slice(request.body)))
            .map_err(|_| CallFault::NotSent)?;
        let answered = async {
            target.boundaries.step_boundary(reach("send"));
            let answer = sender.send_request(wire).await.ok()?;
            let status = answer.status().as_u16();
            let body = Limited::new(answer.into_body(), MOST_REQUEST);
            let body = body.collect().await.ok()?.to_bytes().to_vec();
            Some(Answer { status, body })
        };
        let mut answered = std::pin::pin!(answered);
        let answer = tokio::select! {
            answer = answered.as_mut() => answer,
            _ = connection => answered.await,
        };
        answer.ok_or(CallFault::Unknown)
    };
    tokio::time::timeout(request.time, whole)
        .await
        .unwrap_or(Err(CallFault::Unknown))
}
