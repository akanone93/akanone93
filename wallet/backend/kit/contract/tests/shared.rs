// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The interfaces that many modules implement: each fake passes its suite, and the queues are
//! those of the document.

#![allow(clippy::unwrap_used)]

use core::future::{Future, ready};
use std::collections::BTreeSet;
use std::path::Path;

use kit_contract::shared::closure::{self, ClosureDoor, ClosureFake};
use kit_contract::shared::queue::{self, QueueDoor, QueueFake, QueueKind};
use kit_contract::shared::wallet_use::{self, WalletUseDoor, WalletUseFake};
use kit_contract::suite::Bench;
use kit_contract::{
    Beside, Body, Call, Channel, Door, Halted, Module, Operation, Principal, Value,
};

/// The bench of a fake: it answers from its samples and counts its effects.
macro_rules! bench {
    ($($bench:ident: $door:ident($fake:ident);)+) => {$(
        struct $bench;

        impl Bench for $bench {
            type Door = $door<$fake>;

            fn stage(&self, given: &str) -> impl Future<Output = Self::Door> + Send {
                ready($door($fake::samples(given).unwrap()))
            }

            fn effects(&self, door: &Self::Door) -> impl Future<Output = usize> + Send {
                ready(door.0.effects())
            }
        }
    )+};
}

bench! {
    Closure: ClosureDoor(ClosureFake);
    Queue: QueueDoor(QueueFake);
    Uses: WalletUseDoor(WalletUseFake);
}

const NONE: [&str; 0] = [];

// Verifies: ONB-071, DLV-006.
#[tokio::test]
async fn a_participant_of_a_closure_passes_its_suite() {
    assert_eq!(closure::suite(&Closure, closure::CASES).await, NONE);
}

// Verifies: DLV-006.
#[tokio::test]
async fn the_queue_of_staff_passes_its_suite() {
    assert_eq!(queue::suite(&Queue).await, NONE);
}

// Verifies: WAL-080, DLV-006.
#[tokio::test]
async fn a_module_that_uses_wallets_passes_its_suite() {
    assert_eq!(wallet_use::suite(&Uses, wallet_use::CASES).await, NONE);
}

// Verifies: DLV-004.
#[test]
fn a_kind_of_obligation_without_a_sample_answer_is_no_pass() {
    let without = r#"[{ "name": "a", "operation": "ListObligations",
        "request": { "partyId": "pty_01m8qedc00e008000000000001" }, "answer": {} }]"#;
    let found = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap()
        .block_on(closure::suite(&Closure, without));
    let wanted = "ClosureParticipant.Close: no sample with an answer";
    assert!(found.contains(&wanted.to_owned()), "{found:?}");
}

/// The rows of the table of queues: kind and owner.
fn queues() -> Vec<(String, String)> {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../docs/modules/operations.md"
    );
    let text = std::fs::read_to_string(Path::new(file)).unwrap();
    let table = text.split_once("## 18. Queue kinds").unwrap().1;
    let table = table.split("\n## ").next().unwrap();
    let rows = table.lines().filter(|line| line.starts_with("| `"));
    rows.map(|row| {
        let mut names = row.split('`').skip(1).step_by(2).map(str::to_owned);
        (names.next().unwrap(), names.next().unwrap())
    })
    .collect()
}

// Verifies: DLV-004.
#[test]
fn the_queues_and_their_owners_are_those_of_the_document() {
    let queues = queues();
    let kinds: Vec<&str> = queues.iter().map(|(kind, _)| kind.as_str()).collect();
    let known: Vec<&str> = QueueKind::ALL.iter().map(|kind| kind.code()).collect();
    assert_eq!(known, kinds);
    // `wallets` puts items for reviews of wallets (wallets.md §4.5).
    let mut owners: BTreeSet<&str> = queues.iter().map(|(_, owner)| owner.as_str()).collect();
    owners.insert("wallets");
    let modules = |operation: &Operation| -> BTreeSet<&str> {
        let access = operation.access.iter().flat_map(|a| a.modules);
        access.copied().map(Module::name).collect()
    };
    for operation in queue::OPERATIONS {
        assert_eq!(modules(operation), owners, "{}", operation.name);
    }
}

/// A door that says which operation it was asked for.
struct Named(&'static [Operation]);

impl Door for Named {
    fn operations(&self) -> &'static [Operation] {
        self.0
    }

    fn records_itself(&self, operation: &Operation) -> bool {
        self.holds(operation.full_name).is_some() && operation.changes()
    }

    async fn call(&self, _: &Call, operation: &str, _: Body) -> Result<Body, Halted> {
        let found = Operation::find(self.0, operation).map_err(Halted::from);
        core::future::ready(found.map(|found| Body::new(found.full_name.into()))).await
    }
}

// Verifies: ARC-004.
#[tokio::test]
async fn every_shared_interface_beside_a_module_is_reached_by_its_full_name() {
    let inner = Beside(Named(closure::OPERATIONS), Named(wallet_use::OPERATIONS));
    let door = Beside(Named(queue::OPERATIONS), inner);
    let home = kit_ids::CellId::parse("cel_01jv000000e00800000000000a").unwrap();
    let principal = Principal::public(home, Channel::Ops);
    let call = Call::new(principal, kit_ids::Instant::from_unix_millis(1).unwrap());
    let shared = closure::OPERATIONS.iter().chain(wallet_use::OPERATIONS);
    for operation in shared {
        let given = door.call(&call, operation.full_name, Body::new(Value::Null));
        let given = given.await.unwrap().into_value();
        assert_eq!(given, operation.full_name);
        assert_eq!(door.records_itself(operation), operation.changes());
        // By its short name it is an operation of the module, which has none of this name.
        let short = door.call(&call, operation.name, Body::new(Value::Null));
        assert!(short.await.is_err(), "{}", operation.name);
    }
    for operation in queue::OPERATIONS {
        for name in [operation.name, operation.full_name] {
            let given = door.call(&call, name, Body::new(Value::Null)).await;
            assert_eq!(given.unwrap().into_value(), operation.full_name);
        }
    }
}
