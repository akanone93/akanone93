// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The way from one module of a program to another one in it: the server refuses there what it
//! refuses on a connection, and a program still cannot connect to itself (ADR W-0036). That an
//! allowed call is answered and recorded is shown in the program `people`.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kit_contract::{
    Access, Approval, Assurance, Body, Call, Door, Effect, Halted, Module, Operation,
};
use kit_errors::Class;
use kit_ids::{CellId, SystemClock, SystemRandom};
use kit_program::ask::{Asking, Called, NotDone, OnWork};
use kit_program::ground::{Asked, Audit, Told};
use kit_program::inside::way;
use kit_program::server::{Served, serve_beside};
use kit_program::tls::FolderSource;
use kit_request::{Home, Part, Refused};
use kit_telemetry::Buffer;
use proofs::Env;
use serde_json::json;
use tokio::net::TcpListener;

use crate::authority::{Authority, NOW};

const SERVICE: &str = "wallet.v1.PartyService";
const GET: Called = Called {
    name: "party.Get",
    of: Module::Parties,
    acts: false,
};
const OPERATIONS: &[Operation] = &[Operation {
    name: "Get",
    full_name: "party.Get",
    effect: Effect::Reads,
    access: &[Access::modules(&[Module::Consent], &[Approval::None])],
    permissions: &[],
    feature: "",
    assurance: Assurance::Al0,
    steps: &[],
    acts: &[],
    confirmation: "",
    part: "",
    takes_id: false,
}];

#[derive(Clone, Default)]
struct Counting(Arc<AtomicU64>);

impl Door for Counting {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, _: &Call, _: &str, request: Body) -> Result<Body, Halted> {
        self.0.fetch_add(1, Ordering::SeqCst);
        std::future::ready(Ok(request)).await
    }
}

#[derive(Clone, Default)]
struct Records(Arc<Mutex<Vec<Told>>>);

impl Audit for Records {
    async fn record(&self, _: &Asked, told: Told) -> bool {
        self.0.lock().unwrap().push(told);
        std::future::ready(true).await
    }

    async fn refused(&self, _: &Asked, operation: &'static Operation, _: Refused<'_>) -> bool {
        self.0.lock().unwrap().push(Told {
            operation: Some(operation),
            module: None,
            refused: Some(Class::PermissionDenied),
        });
        std::future::ready(true).await
    }
}

// Verifies: ARC-009, ARC-088, SCR-041.
#[tokio::test(flavor = "multi_thread")]
async fn the_way_inside_a_program_opens_nothing_that_a_connection_would_not() {
    let part = Part::home(Module::Parties).unwrap();
    let home = Home {
        cell: CellId::parse("cel_01m8qedc00e008000000000001").unwrap(),
        env: Env::Test,
        part,
    };
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("inside");
    let authority = Authority::new();
    let own = authority.issue(&[&home.identity(part)], NOW);
    let source = Arc::new(FolderSource::new(authority.folder(&folder, &own)));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (door, records) = (Counting::default(), Records::default());
    let answered = door.0.clone();
    let served = Served {
        home,
        service: SERVICE,
        operations: OPERATIONS,
        shared: &[],
        door: move |_: Asked| door.clone(),
        audit: records.clone(),
        source: source.clone(),
        time: Arc::new(SystemClock),
        random: Arc::new(SystemRandom),
        sink: Arc::new(Buffer::new(64)),
        purposes: None,
        intake: None,
        relay: None,
    };
    let (inside, opened) = way();
    let never = std::future::pending();
    let server = tokio::spawn(serve_beside(
        served,
        listener,
        opened,
        never,
        Duration::ZERO,
    ));

    let asking = |module| Asking::new(module, home, source.clone(), Arc::new(SystemClock));
    let ask = async |asking: Asking, purpose: &str| {
        let time = Duration::from_secs(5);
        let body = json!({});
        let call = asking.call(GET, None, &body, time);
        OnWork::purpose(purpose).during(Box::pin(call)).await
    };
    // `parties` answers no module without a registered purpose, and this one has none. A module
    // of another program is not believed, and neither is an invented purpose.
    let give = "consent.Give";
    for (module, purpose) in [
        (Module::Consent, give),
        (Module::Consent, "consent.Invented"),
        (Module::Cards, Module::Cards.purposes()[0]),
    ] {
        let before = records.0.lock().unwrap().len();
        let beside = asking(module).beside(Module::Parties, inside.clone(), SERVICE);
        let refused = ask(beside, purpose).await;
        assert!(refused.is_err(), "{module:?} {purpose}");
        let told = records.0.lock().unwrap().clone();
        assert!(told.len() > before, "{module:?} {purpose}");
        assert!(told.last().unwrap().refused.is_some());
    }
    // Over a connection a program is still no caller of itself.
    let outside = asking(Module::Consent).reaching(Module::Parties, address, SERVICE);
    assert!(ask(outside, give).await.is_err());
    assert_eq!(answered.load(Ordering::SeqCst), 0);

    // Without a server nothing is sent.
    server.abort();
    drop(server.await);
    let beside = asking(Module::Consent).beside(Module::Parties, inside, SERVICE);
    let gone = ask(beside, give).await;
    assert!(matches!(gone, Err(NotDone::NotSent)), "{gone:?}");
}
