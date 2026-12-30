// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The snapshots of `configuration` over the network. Every module may ask for them (the
//! request layer holds `configuration` open), so the question does not go through the map of
//! calls between modules.

use std::net::SocketAddr;
use std::sync::Arc;

use configuration::{POLL_INTERVAL, Reader, WatchSnapshotsRequest, WatchSnapshotsResponse};
use kit_contract::{Module, Wire};
use kit_flow::Boundaries;
use kit_ids::SystemClock;
use kit_program::client::{self, Request, Target};
use kit_program::tls::CertificateSource;
use kit_request::{Home, Part};

/// Where the snapshots come from.
pub(crate) struct Follower {
    home: Home,
    /// Who asks.
    module: Module,
    source: Arc<dyn CertificateSource>,
    target: Target,
}

impl Follower {
    /// The server of the module `configuration` at this address.
    pub(crate) fn new(
        home: Home,
        module: Module,
        source: Arc<dyn CertificateSource>,
        at: SocketAddr,
    ) -> Option<Self> {
        let target = Target {
            part: Part::home(Module::Configuration)?,
            address: at,
            service: "wallet.v1.ConfigService",
            boundaries: Boundaries::default(),
        };
        Some(Self {
            home,
            module,
            source,
            target,
        })
    }

    /// Asks for what follows the held snapshot; true if something newer was taken. An answer
    /// that cannot be checked keeps the last snapshot, which goes stale by itself.
    pub(crate) async fn follow(&self, reader: &Reader) -> bool {
        let Some(answer) = self.ask(reader).await else {
            return false;
        };
        reader.follow(&answer).unwrap_or(false)
    }

    /// The answer of the server to the number that is held.
    pub(crate) async fn ask(&self, reader: &Reader) -> Option<WatchSnapshotsResponse> {
        let after_number = u64::try_from(reader.snapshot().number).ok()?;
        let body = serde_json::to_vec(&WatchSnapshotsRequest { after_number }.write()).ok()?;
        let request = Request {
            operation: "WatchSnapshots",
            module: Some(self.module),
            purpose: self.module.purposes().first()?,
            body: &body,
            time: POLL_INTERVAL,
            headers: &[],
        };
        let source = self.source.clone();
        let time = Arc::new(SystemClock);
        let answer = client::call(source, self.home, &self.target, request, time).await;
        let answer = answer.ok().filter(|answer| answer.status == 200)?;
        let value = serde_json::from_slice(&answer.body).ok()?;
        WatchSnapshotsResponse::accept(value).ok()
    }
}
