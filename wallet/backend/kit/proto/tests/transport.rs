// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A sample service over the transport of the interfaces.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[allow(
    clippy::all,
    clippy::pedantic,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::indexing_slicing,
    missing_docs,
    unreachable_pub,
    reason = "generated code"
)]
#[rustfmt::skip]
#[path = "gen/service/messages/mod.rs"]
mod messages;

#[allow(
    clippy::all,
    clippy::pedantic,
    missing_docs,
    unreachable_pub,
    reason = "generated code"
)]
#[rustfmt::skip]
#[path = "gen/service/services/mod.rs"]
mod services;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;

use buffa::Message;
use connectrpc::{
    ConnectRpcService, Encodable, Limits, RequestContext, Response, Router, Server, ServiceRequest,
    ServiceResult,
};

use messages::sample::v1::{EchoRequest, EchoResponse};
use services::sample::v1::{EchoService, EchoServiceExt};

const MESSAGE_LIMIT: usize = 1024;

struct Echo;

impl EchoService for Echo {
    #[expect(clippy::unused_async_trait_impl, reason = "the sample answers at once")]
    async fn echo<'a>(
        &'a self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, EchoRequest>,
    ) -> ServiceResult<impl Encodable<EchoResponse> + Send + use<'a>> {
        Response::ok(EchoResponse {
            text: request.text.to_owned(),
            minor_units: request.minor_units,
            ..Default::default()
        })
    }
}

async fn serve() -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let router = Arc::new(Echo).register(Router::new());
    let limits = Limits::default()
        .with_max_request_body_size(MESSAGE_LIMIT)
        .with_max_message_size(MESSAGE_LIMIT);
    let service = ConnectRpcService::new(router).with_limits(limits);
    #[expect(
        clippy::disallowed_methods,
        reason = "the server of the sample ends with the run time of its test"
    )]
    tokio::spawn(Server::from_listener(listener).serve_with_service(service));
    address
}

/// Sends one plain HTTP/1.1 request and returns the status and the body.
async fn post(address: SocketAddr, content_type: &'static str, body: Vec<u8>) -> (String, Vec<u8>) {
    tokio::task::spawn_blocking(move || {
        let mut stream = TcpStream::connect(address).unwrap();
        let head = format!(
            "POST /sample.v1.EchoService/Echo HTTP/1.0\r\nHost: localhost\r\n\
             Content-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(head.as_bytes()).unwrap();
        stream.write_all(&body).unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        let end = answer.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let body = answer.split_off(end.checked_add(4).unwrap());
        let head = String::from_utf8(answer).unwrap();
        (head.lines().next().unwrap().to_owned(), body)
    })
    .await
    .unwrap()
}

// Verifies: ARC-007.
#[tokio::test]
async fn answers_binary_over_plain_http() {
    let address = serve().await;
    let request = EchoRequest {
        text: "a".to_owned(),
        minor_units: i64::MAX,
        ..Default::default()
    };
    let (status, body) = post(address, "application/proto", request.encode_to_vec()).await;
    assert_eq!(status, "HTTP/1.0 200 OK");
    let answer = EchoResponse::decode_from_slice(&body).unwrap();
    assert_eq!((answer.text.as_str(), answer.minor_units), ("a", i64::MAX));
}

// Verifies: ARC-007.
#[tokio::test]
async fn answers_plain_json_with_integers_as_text() {
    let address = serve().await;
    let request = br#"{"text":"a","minorUnits":"9223372036854775807"}"#.to_vec();
    let (status, body) = post(address, "application/json", request).await;
    assert_eq!(status, "HTTP/1.0 200 OK");
    assert_eq!(
        String::from_utf8(body).unwrap(),
        r#"{"text":"a","minorUnits":"9223372036854775807"}"#
    );
}

// Verifies: ARC-007.
#[tokio::test]
async fn refuses_a_message_over_the_size_limit() {
    let address = serve().await;
    let request = format!(r#"{{"text":"{}"}}"#, "a".repeat(MESSAGE_LIMIT)).into_bytes();
    let (status, body) = post(address, "application/json", request).await;
    assert_ne!(status, "HTTP/1.0 200 OK");
    assert!(
        String::from_utf8(body)
            .unwrap()
            .contains("resource_exhausted")
    );
}
