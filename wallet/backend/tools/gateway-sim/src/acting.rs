// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A program of the cell that only writes down what reaches it, behind a real connection with the
//! certificates of the cell.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use hyper::{HeaderMap, Method};
use kit_ids::{Clock as _, SystemClock};
use kit_request::{Home, Part};
use kit_wire::public::{Arrived, Bounds, Entry, Handler, Reply, serve_entry};
use kit_wire::tls::CertificateSource;
use rcgen::{BasicConstraints, CertificateParams, IsCa, Issuer, KeyPair, SanType};
use rustls::ServerConfig;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::sign::CertifiedKey;
use tokio::net::TcpListener;

use crate::sure::Sure as _;

/// The authority of the cell and the certificate of one program.
#[derive(Debug)]
struct Cell {
    authority: CertificateDer<'static>,
    own: Arc<CertifiedKey>,
}

impl CertificateSource for Cell {
    fn own(&self) -> Option<Arc<CertifiedKey>> {
        Some(self.own.clone())
    }

    fn authority(&self) -> Option<CertificateDer<'static>> {
        Some(self.authority.clone())
    }

    fn withdrawn(&self, _: &CertificateDer<'_>) -> bool {
        false
    }
}

fn issue(
    issuer: &Issuer<'_, KeyPair>,
    name: &str,
) -> (CertificateDer<'static>, PrivateKeyDer<'static>) {
    let key = KeyPair::generate().sure();
    let mut params = CertificateParams::default();
    // A certificate of a program lives at most an hour.
    let now = SystemClock.now().unix_millis();
    let now = Duration::from_millis(u64::try_from(now).sure());
    let quarter = Duration::from_mins(15);
    let start = rcgen::date_time_ymd(1970, 1, 1);
    params.not_before = start
        .checked_add((now.saturating_sub(quarter)).try_into().sure())
        .sure();
    params.not_after = start
        .checked_add((now.saturating_add(quarter)).try_into().sure())
        .sure();
    params
        .subject_alt_names
        .push(SanType::URI(name.try_into().sure()));
    let certificate = params.signed_by(&key, issuer).sure();
    let secret = PrivateKeyDer::try_from(key.serialize_der()).sure();
    (certificate.der().clone(), secret)
}

/// One request that arrived.
pub struct Reached {
    /// The path.
    pub path: String,
    /// The headers.
    pub headers: HeaderMap,
    /// The content.
    pub body: Vec<u8>,
}

impl Reached {
    /// The value of a header.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name)?.to_str().ok()
    }
}

/// The program, as its caller sees it.
pub struct Acting {
    /// Where it listens.
    pub address: SocketAddr,
    /// The certificates of the caller.
    pub source: Arc<dyn CertificateSource>,
    seen: Arc<Mutex<Vec<Reached>>>,
}

struct Notes {
    seen: Arc<Mutex<Vec<Reached>>>,
    status: u16,
    body: &'static str,
}

impl Handler for Notes {
    fn most(&self, _: &Method, _: &str) -> Option<usize> {
        Some(1_000)
    }

    fn answer(&self, arrived: Arrived) -> impl Future<Output = Reply> + Send {
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.push(Reached {
            path: arrived.path,
            headers: arrived.headers,
            body: arrived.body.to_vec(),
        });
        std::future::ready(Reply {
            status: self.status,
            headers: Vec::new(),
            body: self.body.as_bytes().to_vec(),
        })
    }
}

impl Acting {
    /// The program `part` of the cell of `home`, which answers so; without an answer nobody
    /// listens there.
    pub async fn start(home: Home, part: Part, answer: Option<(u16, &'static str)>) -> Self {
        let key = KeyPair::generate().sure();
        let mut params = CertificateParams::default();
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        let authority = params.self_signed(&key).sure().der().clone();
        let issuer = Issuer::new(params, key);
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let (own, secret) = issue(&issuer, &home.identity(home.part));
        let own = CertifiedKey::from_der(vec![own], secret, &provider).sure();
        let listener = TcpListener::bind("127.0.0.1:0").await.sure();
        let address = listener.local_addr().sure();
        let seen = Arc::<Mutex<Vec<Reached>>>::default();
        if let Some((status, body)) = answer {
            let (certificate, secret) = issue(&issuer, &home.identity(part));
            let config = ServerConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .sure()
                .with_no_client_auth()
                .with_single_cert(vec![certificate], secret)
                .sure();
            let config = Arc::new(config);
            let entry: Entry = Arc::new(move || Some(config.clone()));
            let bounds = Bounds {
                connections: 10,
                per_address: 5,
                per_minute: 100,
                time: Duration::from_secs(5),
            };
            let notes = Notes {
                seen: seen.clone(),
                status,
                body,
            };
            let (clock, never) = (Arc::new(SystemClock), std::future::pending());
            let grace = Duration::from_secs(1);
            let served = serve_entry(notes, (entry, clock), bounds, listener, never, grace);
            #[expect(
                clippy::disallowed_methods,
                reason = "a simulator for tests: the task ends with the runtime of its test"
            )]
            tokio::spawn(served);
        }
        let source = Arc::new(Cell {
            authority,
            own: Arc::new(own),
        });
        Self {
            address,
            source,
            seen,
        }
    }

    /// Everything that has reached it since the last time.
    #[must_use]
    pub fn take(&self) -> Vec<Reached> {
        std::mem::take(&mut *self.seen.lock().unwrap_or_else(PoisonError::into_inner))
    }
}
