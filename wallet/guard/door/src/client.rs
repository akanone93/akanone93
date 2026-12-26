// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One call to another part, whose certificate must name it.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{BodyExt as _, Full, Limited};
use hyper_util::rt::TokioIo;
use rustls::pki_types::ServerName;
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

use crate::boundary::{Boundaries, Moment};
use crate::tls::Files;

/// Sends one request, with the header `wallet-key` if it has one, and gives status and body; `None` where no whole answer came in time, so
/// that nothing is known.
pub async fn post(
    files: &Files,
    to: (SocketAddr, String),
    call: (&str, Option<&str>),
    body: String,
    time: Duration,
) -> Option<(u16, Vec<u8>)> {
    post_at(&Boundaries::default(), files, to, call, body, time).await
}

/// [`post`] with the step boundaries of the caller (`VER-050`).
pub async fn post_at(
    boundaries: &Boundaries,
    files: &Files,
    (address, part): (SocketAddr, String),
    (path, key): (&str, Option<&str>),
    body: String,
    time: Duration,
) -> Option<(u16, Vec<u8>)> {
    let config = files.client(part).ok()?;
    let whole = async {
        boundaries.step_boundary(Moment::BeforeConnecting);
        let socket = TcpStream::connect(address).await.ok()?;
        let name = ServerName::from(address.ip());
        let tls = TlsConnector::from(Arc::new(config));
        let stream = tls.connect(name, socket).await.ok()?;
        let handshake = hyper::client::conn::http1::handshake(TokioIo::new(stream));
        let (mut sender, connection) = handshake.await.ok()?;
        let mut wire = hyper::Request::post(path);
        if let Some(key) = key {
            wire = wire.header("wallet-key", key);
        }
        let wire = wire
            .header("host", address.to_string())
            .header("content-type", "application/json")
            .body(Full::new(Bytes::from(body)))
            .ok()?;
        let answered = async {
            boundaries.step_boundary(Moment::BeforeSending);
            let answer = sender.send_request(wire).await.ok()?;
            let status = answer.status().as_u16();
            let body = Limited::new(answer.into_body(), 1 << 20);
            let body = body.collect().await.ok()?.to_bytes().to_vec();
            boundaries.step_boundary(Moment::BeforeStoring);
            Some((status, body))
        };
        let mut answered = std::pin::pin!(answered);
        tokio::select! {
            answer = answered.as_mut() => answer,
            _ = connection => answered.await,
        }
    };
    tokio::time::timeout(time, whole).await.ok().flatten()
}
