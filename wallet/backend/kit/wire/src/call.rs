// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One request to another program of the cell, as JSON over HTTP/1.1 and TLS between parts.
//! Every call has a connection of its own, so the certificate of the other side is checked
//! again each time.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{BodyExt as _, Full, Limited};
use hyper_util::rt::TokioIo;
use kit_contract::Module;
use kit_request::{Home, Part};
use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

use crate::tls::{CertificateSource, Time};

/// The most bytes of one request and of one answer.
pub const MOST_REQUEST: usize = 1 << 20;

/// Where a service listens.
#[derive(Clone, Copy)]
pub struct Place<'a> {
    /// The program, as its certificate names it.
    pub part: Part,
    /// Its address.
    pub address: SocketAddr,
    /// The full name of its service.
    pub service: &'a str,
}

/// Told before the connection (`connect`) and before the request (`send`), where a test stops
/// the caller.
#[derive(Clone, Copy)]
#[expect(
    missing_debug_implementations,
    reason = "a function says nothing about itself"
)]
pub struct Steps<'a>(pub &'a (dyn Fn(&'static str) + Sync));

impl Steps<'_> {
    fn step_boundary(self, step: &'static str) {
        (self.0)(step);
    }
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

/// Sends one request to another program.
///
/// # Errors
/// See [`CallFault`].
pub async fn call(
    source: Arc<dyn CertificateSource>,
    home: Home,
    place: Place<'_>,
    request: Request<'_>,
    time: Time,
    steps: Steps<'_>,
) -> Result<Answer, CallFault> {
    let not_sent = |_| CallFault::NotSent;
    let config =
        crate::tls::client(source, home, place.part, time).map_err(|_| CallFault::NotSent)?;
    let connect = async {
        steps.step_boundary("connect");
        let socket = TcpStream::connect(place.address).await.map_err(not_sent)?;
        // The name is that of the certificate, checked by the verifier; this one is not sent.
        let name = ServerName::from(place.address.ip());
        let tls = TlsConnector::from(Arc::new(config));
        tls.connect(name, socket).await.map_err(not_sent)
    };
    exchange(connect, place, request, steps).await
}

/// Sends the request over the connection that `connect` makes and waits for the answer.
///
/// # Errors
/// See [`CallFault`].
pub async fn exchange<S>(
    connect: impl Future<Output = Result<S, CallFault>>,
    place: Place<'_>,
    request: Request<'_>,
    steps: Steps<'_>,
) -> Result<Answer, CallFault>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let whole = async {
        let stream = TokioIo::new(connect.await?);
        let (mut sender, connection) = hyper::client::conn::http1::handshake(stream)
            .await
            .map_err(|_| CallFault::NotSent)?;
        let mut wire = hyper::Request::post(format!("/{}/{}", place.service, request.operation))
            .header("host", place.address.to_string())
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
            steps.step_boundary("send");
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
