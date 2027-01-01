// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Another part of the cell that answers what the test says and keeps what it was asked.

#![allow(
    clippy::unused_async_trait_impl,
    reason = "the interface is asynchronous, the stand-in answers at once"
)]

use std::net::SocketAddr;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kit_contract::{Body, Call, Door, Halted, Module, Operation, Principal, Value};
use kit_ids::{SystemClock, SystemRandom};
use kit_program::ground::{Asked, Audit, Told};
use kit_program::server::{Served, serve};
use kit_program::tls::FolderSource;
use kit_request::{Part, Purposes};
use kit_telemetry::Buffer;

use crate::harness::{Authority, NOW, home};

type Answers = dyn Fn(&str, &Value) -> Value + Send + Sync;

#[derive(Clone)]
struct Stub {
    operations: &'static [Operation],
    answers: Arc<Answers>,
    heard: Arc<Mutex<Vec<(String, Value)>>>,
}

impl Door for Stub {
    fn operations(&self) -> &'static [Operation] {
        self.operations
    }

    async fn call(&self, _: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        let request = request.into_value();
        let answer = (self.answers)(operation, &request);
        let mut heard = self.heard.lock().unwrap();
        heard.push((operation.to_owned(), request));
        drop(heard);
        Ok(Body::new(answer))
    }
}

#[derive(Clone)]
struct Unrecorded;

impl Audit for Unrecorded {
    async fn record(&self, _: &Asked, _: Told) -> bool {
        true
    }

    async fn read(&self, _: &Asked, _: &Principal, _: &'static Operation, _: u64) -> bool {
        true
    }
}

/// What `messages` and the jobs of `onboarding` and `trust` may ask without a person, and no more
/// (`ARC-088`).
const PURPOSES: &str = "instances 1\n\
    party.GetMasked messages message.Send 6000 \
    party.partyId,party.kind,party.state,party.level,party.language,party.phone,party.email\n\
    party.Get messages message.Send 6000 partyId,data.contacts\n\
    consent.Check messages message.Send 6000 allowed\n\
    consent.Check marketplace market.ListAccess 6000 allowed\n\
    party.GetMasked onboarding onboarding.SubmitStep 6000 \
    party.partyId,party.kind,party.state,party.level\n\
    party.SetLevel onboarding onboarding.SubmitStep 6000 partyId,level\n\
    consent.Give onboarding onboarding.SubmitStep 6000 record\n\
    party.ListRelations savings savings.CreateGoal 6000 relations,nextPageToken\n\
    risk.SetProtection trust trust.ReportFraud 6000 effectiveFrom\n\
    identity.EndSession trust trust.ReportFraud 6000 ended\n\
    party.SetStatus onboarding onboarding.SubmitStep 6000 partyId,state\n\
    identity.BlockAccess onboarding onboarding.SubmitStep 6000 access\n\
    consent.ConfirmClosed onboarding onboarding.SubmitStep 6000 request\n";

/// One part that runs in the test itself.
pub struct Neighbour {
    pub address: SocketAddr,
    heard: Arc<Mutex<Vec<(String, Value)>>>,
    server: tokio::task::JoinHandle<()>,
}

impl Neighbour {
    pub async fn new(
        (folder, authority): (&Path, &Authority),
        (module, service, operations): (Module, &'static str, &'static [Operation]),
        answers: impl Fn(&str, &Value) -> Value + Send + Sync + 'static,
    ) -> Self {
        let plain = (module, service, operations);
        Self::sharing((folder, authority), plain, &[], answers).await
    }

    /// The same for a module that also has these shared interfaces.
    pub async fn sharing(
        (folder, authority): (&Path, &Authority),
        (module, service, operations): (Module, &'static str, &'static [Operation]),
        shared: &'static [&'static [Operation]],
        answers: impl Fn(&str, &Value) -> Value + Send + Sync + 'static,
    ) -> Self {
        let part = Part::home(module).unwrap();
        let own = authority.issue(&[&home(part).identity(part)], NOW);
        let source = authority.folder(&folder.join(module.name()), &own);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let heard = Arc::default();
        let door = Stub {
            operations,
            answers: Arc::new(answers),
            heard: Arc::clone(&heard),
        };
        let served = Served {
            home: home(part),
            service,
            operations,
            shared,
            door: move |_: Asked| door.clone(),
            audit: Unrecorded,
            source: Arc::new(FolderSource::new(source)),
            time: Arc::new(SystemClock),
            random: Arc::new(SystemRandom),
            sink: Arc::new(Buffer::new(64)),
            purposes: Purposes::read(PURPOSES).map(Arc::new),
            intake: None,
            relay: None,
        };
        let server = tokio::spawn(async move {
            let never = std::future::pending();
            drop(serve(served, listener, never, Duration::ZERO).await);
        });
        Self {
            address,
            heard,
            server,
        }
    }

    /// What it was asked with this operation so far.
    pub fn asked(&self, operation: &str) -> Vec<Value> {
        let heard = self.heard.lock().unwrap();
        let of = heard.iter().filter(|(name, _)| name == operation);
        of.map(|(_, request)| request.clone()).collect()
    }
}

impl Drop for Neighbour {
    fn drop(&mut self) {
        self.server.abort();
    }
}
