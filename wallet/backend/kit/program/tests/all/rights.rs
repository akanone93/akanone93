// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `party.CheckRight` over the network: what a part takes as a yes, and that everything else,
//! silence included, is a no.

use std::sync::Arc;
use std::time::{Duration, Instant};

use kit_contract::{
    Access, Approval, Assurance, Body, Call, Caller, Code, Door, Effect, EntityRef, Halted, Module,
    Operation,
};
use kit_errors::GeneralError;
use kit_flow::Boundaries;
use kit_ids::{PartyId, SystemClock, SystemRandom};
use kit_program::client::Target;
use kit_program::ground::{Asked, Audit, RightsSource, Told};
use kit_program::rights::{OF_HELPERS, PARTY_SERVICE, PartyRights, RIGHTS_DEADLINE};
use kit_program::server::{Served, serve};
use kit_program::tls::FolderSource;
use kit_request::Part;
use kit_telemetry::Buffer;
use tokio::net::TcpListener;

use crate::attack::{Cell, SERVER};
use crate::authority::NOW;
use crate::passes::op;

const MAY: &str = "pty_01jv000000e00800000000000j";
const MAY_NOT: &str = "pty_01jv000000e00800000000000g";
const FATHER: &str = "pty_01jv000000e00800000000000m";
const SILENT: &str = "pty_01jv000000e00800000000000k";

const ASKERS: &[Access] = &[Access::modules(
    &[
        Module::Messages,
        Module::Movement,
        Module::Transfers,
        Module::Wallets,
    ],
    &[Approval::None],
)];
static OPERATIONS: &[Operation] = &[Operation {
    name: "CheckRight",
    full_name: "party.CheckRight",
    effect: Effect::Reads,
    access: ASKERS,
    permissions: &[],
    feature: "",
    assurance: Assurance::Al0,
    steps: &[],
    acts: &[],
    confirmation: "",
    part: "",
    takes_id: false,
}];

/// Says yes to `view` and `approve` for one company, and nothing at all for another.
struct People;

impl Door for People {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, _: &str, request: Body) -> Result<Body, Halted> {
        let asked = request.into_value();
        let member = |name| asked.get(name).and_then(serde_json::Value::as_str);
        assert!(member("partyId").is_some());
        assert_eq!(call.principal().caller(), Caller::System);
        let right = member("right").unwrap_or_default();
        match member("forRef") {
            Some(SILENT) => std::future::pending().await,
            Some(MAY) if right == "view" || right == "approve" => Ok(Body::new(
                serde_json::json!({ "relationId": "rel_01jv000000e00800000000000j" }),
            )),
            // The rights of an adult who acts for another adult.
            Some(FATHER) if right == "help.view" || right == "help.pay_named" => Ok(Body::new(
                serde_json::json!({ "relationId": "rel_01jv000000e00800000000000m" }),
            )),
            _ => Err(GeneralError::NotAllowed.into()),
        }
    }
}

struct Unrecorded;

impl Audit for Unrecorded {
    async fn record(&self, _: &Asked, _: Told) -> bool {
        true
    }
}

/// The part `people`, and what a module of `service/messages` needs to ask it.
async fn people(cell: &Cell) -> PartyRights {
    people_for(cell, SERVER).await
}

/// The same for the modules of another part.
async fn people_for(cell: &Cell, asker: Part) -> PartyRights {
    let part = Part::home(Module::Parties).unwrap();
    let home = cell.home(part);
    let source = |part: Part, folder: &str| {
        let own = cell
            .authority
            .issue(&[&cell.home(part).identity(part)], NOW);
        let folder = cell.folder.join(folder);
        Arc::new(FolderSource::new(cell.authority.folder(&folder, &own)))
    };
    let served = Served {
        home,
        service: PARTY_SERVICE,
        operations: OPERATIONS,
        shared: &[],
        door: |_: Asked| People,
        audit: Unrecorded,
        source: source(part, "people"),
        time: Arc::new(SystemClock),
        random: Arc::new(SystemRandom),
        sink: Arc::new(Buffer::new(64)),
        purposes: None,
        intake: None,
        relay: None,
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let never = std::future::pending();
        serve(served, listener, never, Duration::ZERO)
            .await
            .unwrap();
    });
    PartyRights {
        home: cell.home(asker),
        people: Target {
            part,
            address,
            service: PARTY_SERVICE,
            boundaries: Boundaries::default(),
        },
        source: source(asker, "asker"),
        time: Arc::new(SystemClock),
    }
}

// Verifies: PTY-060, PTY-061, ARC-087.
#[tokio::test(flavor = "multi_thread")]
async fn a_right_counts_only_when_people_says_yes_in_time() {
    static READ: Operation = op("message.GetPreferences", Effect::Reads, ASKERS);
    static CHANGE: Operation = op("message.SetPreferences", Effect::Writes, ASKERS);
    let named: &'static [&'static str] = &["approve", "operate", "wallet.message.send"];
    let named = Box::leak(Box::new(Operation {
        permissions: named,
        ..op("message.SetPreferences", Effect::Writes, ASKERS)
    }));
    let cell = Cell::empty("rights").await;
    let mut rights = people(&cell).await;
    let person = PartyId::new(&SystemClock, &SystemRandom);
    let whom = |text: &str| EntityRef::parse(text).unwrap();
    let code = |text: &str| Code::parse(text).unwrap();
    let may = whom(MAY);
    let held = rights.rights(person, &may, named).await;
    assert_eq!(held, Some(vec![code("approve")]));
    let read = rights.rights(person, &may, &READ).await;
    assert_eq!(read, Some(vec![code("view")]));
    // A change that names no right of its own cannot be asked about.
    assert_eq!(rights.rights(person, &may, &CHANGE).await, None);
    let other = whom(MAY_NOT);
    assert_eq!(rights.rights(person, &other, &READ).await, None);
    assert_eq!(rights.rights(person, &other, named).await, None);
    let began = Instant::now();
    let silent = whom(SILENT);
    assert_eq!(rights.rights(person, &silent, named).await, None);
    assert!(began.elapsed() < RIGHTS_DEADLINE + Duration::from_secs(1));
    rights.people.address = "127.0.0.1:1".parse().unwrap();
    assert_eq!(rights.rights(person, &may, &READ).await, None);
}

// Verifies: PTY-121.
#[tokio::test(flavor = "multi_thread")]
async fn a_helper_reaches_only_what_the_list_opens() {
    static LIST: Operation = op("wallet.List", Effect::Reads, ASKERS);
    static SUBMIT: Operation = op("movement.Submit", Effect::Writes, ASKERS);
    static CANCEL: Operation = op("movement.Cancel", Effect::Writes, ASKERS);
    static ALL: Operation = op("movement.List", Effect::Reads, ASKERS);
    static OFFER: Operation = op("transfer.Prepare", Effect::Writes, ASKERS);
    static PAYEES: Operation = op("transfer.ListPayees", Effect::Reads, ASKERS);
    let person = PartyId::new(&SystemClock, &SystemRandom);
    let father = EntityRef::parse(FATHER).unwrap();
    let asked: [(Module, &'static Operation, Option<&str>); 6] = [
        (Module::Wallets, &LIST, Some("help.view")),
        (Module::Movement, &SUBMIT, Some("help.pay_named")),
        (Module::Movement, &CANCEL, None),
        (Module::Movement, &ALL, None),
        (Module::Transfers, &OFFER, Some("help.pay_named")),
        (Module::Transfers, &PAYEES, None),
    ];
    for (module, operation, wanted) in asked {
        let cell = Cell::empty("helpers").await;
        let rights = people_for(&cell, Part::home(module).unwrap()).await;
        let held = rights.rights(person, &father, operation).await;
        let wanted = wanted.map(|right| vec![Code::parse(right).unwrap()]);
        assert_eq!(held, wanted, "{}", operation.full_name);
    }
}

// Verifies: PTY-121.
#[test]
fn every_operation_open_to_helpers_is_one_of_a_customer_and_changes_nothing_of_the_person() {
    let services = kit_declared::SERVICES.iter();
    let all: Vec<_> = services.flat_map(|one| one.operations.iter()).collect();
    for (name, rights) in OF_HELPERS {
        let found = all.iter().find(|one| one.full_name == name).unwrap();
        let customer = found
            .access
            .iter()
            .find(|one| one.caller == Caller::Customer);
        assert!(customer.is_some() && rights.iter().all(|one| one.starts_with("help.")));
        let pays = rights.contains(&"help.pay");
        assert!(pays || found.effect == Effect::Reads, "{name}");
        assert!(!["party", "identity", "consent"].contains(&name.split('.').next().unwrap()));
    }
}
