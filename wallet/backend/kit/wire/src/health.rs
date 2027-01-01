// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `GET /livez` and `GET /readyz`, only on the machine itself, per dependency and without any
//! value of a person or of the configuration (`ARC-043`).

use std::convert::Infallible;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bytes::Bytes;
use http_body_util::Full;
use hyper::server::conn::http1;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::net::TcpListener;

const LONGEST: Duration = Duration::from_secs(2);

/// The answer of one dependency.
pub type Ready = Pin<Box<dyn Future<Output = bool> + Send>>;
/// Asks one dependency.
pub type Probe = Box<dyn Fn() -> Ready + Send + Sync>;

/// The state of the program.
pub struct Health {
    /// Each dependency by its name.
    pub dependencies: Vec<(&'static str, Probe)>,
    /// Set as soon as the program stops: it cannot serve any more.
    pub stopping: Arc<AtomicBool>,
}

impl Health {
    /// Whether the program can serve, and the state of each dependency.
    pub async fn ready(&self) -> (bool, String) {
        let mut all = !self.stopping.load(Ordering::SeqCst);
        let mut states = serde_json::Map::new();
        for (name, probe) in &self.dependencies {
            let ready = tokio::time::timeout(LONGEST, probe()).await;
            let ready = ready.unwrap_or(false);
            all &= ready;
            let word = if ready { "ok" } else { "fail" };
            states.insert((*name).to_owned(), word.into());
        }
        (all, serde_json::Value::Object(states).to_string())
    }

    async fn answer<B>(&self, request: Request<B>) -> Response<Full<Bytes>> {
        let (status, body) = match (request.method(), request.uri().path()) {
            (&Method::GET, "/livez") => (StatusCode::OK, String::new()),
            (&Method::GET, "/readyz") => match self.ready().await {
                (true, states) => (StatusCode::OK, states),
                (false, states) => (StatusCode::SERVICE_UNAVAILABLE, states),
            },
            _ => (StatusCode::NOT_FOUND, String::new()),
        };
        let mut answer = Response::new(Full::new(Bytes::from(body)));
        *answer.status_mut() = status;
        answer
    }
}

/// Answers until the task is dropped. A listener that other machines reach is not served.
pub async fn serve(health: Arc<Health>, listener: TcpListener) {
    if !listener.local_addr().is_ok_and(|a| a.ip().is_loopback()) {
        return;
    }
    loop {
        let Ok((socket, _)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        let health = health.clone();
        // One at a time: the caller is on this machine, and a probe is short.
        let service = hyper::service::service_fn(move |request| {
            let health = health.clone();
            async move { Ok::<_, Infallible>(health.answer(request).await) }
        });
        let mut builder = http1::Builder::new();
        builder.timer(TokioTimer::new()).keep_alive(false);
        let connection = builder.serve_connection(TokioIo::new(socket), service);
        drop(tokio::time::timeout(LONGEST, connection).await);
    }
}
