// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The HTTP client of the store: hyper over rustls, one connection for one request, to the
//! configured address whatever the request names.

use std::fmt;
use std::net::SocketAddr;
use std::sync::Arc;

use async_trait::async_trait;
use http::header::{HOST, HeaderValue};
use http::uri::{PathAndQuery, Uri};
use http_body_util::BodyExt as _;
use hyper::client::conn::http1;
use hyper_util::rt::TokioIo;
use object_store::ClientOptions;
use object_store::client::{
    HttpClient, HttpConnector, HttpError, HttpErrorKind, HttpRequest, HttpResponse,
    HttpResponseBody, HttpService,
};
use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio_rustls::TlsConnector;

#[derive(Clone)]
pub(crate) struct Connector {
    address: SocketAddr,
    tls: Option<TlsConnector>,
}

impl Connector {
    pub(crate) fn new(address: SocketAddr, tls: Option<rustls::ClientConfig>) -> Self {
        Self {
            address,
            tls: tls.map(|config| TlsConnector::from(Arc::new(config))),
        }
    }
}

impl fmt::Debug for Connector {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Connector(..)")
    }
}

impl HttpConnector for Connector {
    fn connect(&self, _: &ClientOptions) -> object_store::Result<HttpClient> {
        Ok(HttpClient::new(self.clone()))
    }
}

fn fault(kind: HttpErrorKind) -> impl Fn(Box<dyn std::error::Error + Send + Sync>) -> HttpError {
    move |cause| HttpError::new_boxed(kind, cause)
}

async fn send<S>(stream: S, request: HttpRequest) -> Result<HttpResponse, HttpError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let connecting = fault(HttpErrorKind::Connect);
    let (mut sender, connection) = http1::handshake(TokioIo::new(stream))
        .await
        .map_err(|cause| connecting(Box::new(cause)))?;
    #[expect(
        clippy::disallowed_methods,
        reason = "the connection ends with the body of its answer, which no job can hold"
    )]
    tokio::spawn(connection);
    let answer = sender.send_request(request).await;
    let answer = answer.map_err(|cause| fault(HttpErrorKind::Interrupted)(Box::new(cause)))?;
    Ok(answer.map(|body| {
        let cut = |cause: hyper::Error| HttpError::new(HttpErrorKind::Interrupted, cause);
        HttpResponseBody::new(body.map_err(cut))
    }))
}

/// The form of a request over one connection: the path alone, and the host as a header.
fn direct(mut request: HttpRequest) -> Option<HttpRequest> {
    let host = HeaderValue::from_str(request.uri().authority()?.as_str()).ok()?;
    let path = request.uri().path_and_query().cloned();
    let path = path.unwrap_or_else(|| PathAndQuery::from_static("/"));
    *request.uri_mut() = Uri::from(path);
    request.headers_mut().insert(HOST, host);
    Some(request)
}

#[async_trait]
impl HttpService for Connector {
    async fn call(&self, request: HttpRequest) -> Result<HttpResponse, HttpError> {
        let connecting = fault(HttpErrorKind::Connect);
        let request = direct(request)
            .ok_or_else(|| fault(HttpErrorKind::Request)("no address in a request".into()))?;
        let stream = TcpStream::connect(self.address).await;
        let stream = stream.map_err(|cause| connecting(Box::new(cause)))?;
        match &self.tls {
            None => send(stream, request).await,
            Some(tls) => {
                let name = ServerName::from(self.address.ip());
                let stream = tls.connect(name, stream).await;
                let stream = stream.map_err(|cause| connecting(Box::new(cause)))?;
                send(stream, request).await
            }
        }
    }
}
