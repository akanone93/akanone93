// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A call of a person that a service hands on to the module behind it, over real connections.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use kit_contract::{Body, Call, Door, Halted, Module, Operation};
use kit_errors::GeneralError;
use kit_ids::SystemClock;
use kit_program::ask::Asking;
use kit_program::ground::Persons;
use kit_program::relay::Relay;
use kit_program::tls::FolderSource;
use kit_request::{EdgePart, Part};
use kit_testdb::TestDb;

use crate::attack::{Cell, Sent, database, run};
use crate::authority::NOW;

const BEHIND: &str = "wallet.v1.MovementService";
const FRONT: &str = "wallet.v1.AccountService";

/// An operation that a person calls, as the module behind it declares it.
fn operations() -> &'static [Operation] {
    let all = kit_declared::SERVICES.iter();
    let mut found = all.filter(|service| service.module == Module::Movement);
    found.next().unwrap().operations
}

/// The refusals that the module behind has recorded.
const REFUSED: &str = "SELECT count(*) FROM permits.kit_records WHERE kind = 'denied'";

/// Counts what the module behind has carried out.
#[derive(Clone)]
struct Acts(Arc<AtomicU32>);

impl Door for Acts {
    fn operations(&self) -> &'static [Operation] {
        operations()
    }

    async fn call(&self, _: &Call, _: &str, _: Body) -> Result<Body, Halted> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Err(GeneralError::NotFound.into())
    }
}

/// The service in front has no operation of its own here: whatever arrives was not for it.
struct Nothing;

impl Door for Nothing {
    fn operations(&self) -> &'static [Operation] {
        &[]
    }

    async fn call(&self, _: &Call, _: &str, _: Body) -> Result<Body, Halted> {
        unreachable!("the service in front carries nothing out")
    }
}

fn persons(cell: &Cell, part: &str) -> Persons {
    Persons {
        setup: cell.world.setup(part),
        keys: cell.world.keys.clone(),
        rights: None,
        approvals: None,
    }
}

async fn listed() -> TestDb {
    let db = database().await;
    run(&db, "SELECT kit.set_record_limit('permits', 1000, 2000)");
    let list = "INSERT INTO permits.kit_copy_list (owner, n, as_of) VALUES ('identity', 1, now())";
    run(&db, list);
    db
}

// Verifies: ARC-087, PLT-070.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_is_handed_on_with_its_pass_and_the_module_behind_acts_for_the_person() {
    let cell = Cell::new("relay").await;
    let (front, behind) = (
        Part::home(Module::Accounts).unwrap(),
        Part::home(Module::Movement).unwrap(),
    );
    let seen = Arc::new(AtomicU32::new(0));
    let acts = Acts(seen.clone());
    let books = listed().await;
    let named = (BEHIND, operations(), None);
    let door = move |_| acts.clone();
    let target = cell.running(&books, behind, persons(&cell, "engine"), named, door);
    let behind_it = target.await;

    let own = cell
        .authority
        .issue(&[&cell.home(front).identity(front)], NOW);
    let folder = cell.authority.folder(&cell.folder.join("front"), &own);
    let source = Arc::new(FolderSource::new(folder));
    let clock = Arc::new(SystemClock);
    let asking = Asking::new(Module::Accounts, cell.home(front), source, clock);
    let asking = asking.reaching(Module::Movement, behind_it.address, BEHIND);
    let relay = Relay::new(Module::Accounts, asking);
    let relay = relay.with(Module::Movement, BEHIND, operations());
    let named = (FRONT, &[][..], Some(Arc::new(relay)));
    let to = cell.running(
        &cell.db,
        front,
        persons(&cell, "service/accounts"),
        named,
        |_| Nothing,
    );
    let mut to = to.await;
    to.service = BEHIND;

    let body = r#"{"n":10}"#;
    let pass = |operation: &'static str| {
        cell.pass(|make| {
            make.op = operation;
            make.content = body.as_bytes();
        })
    };
    let sent = |pass| Sent {
        from: Part::Edge(EdgePart::Api),
        operation: "Quote",
        body,
        ..Sent::add(pass)
    };
    let fresh = || run(&books, "UPDATE permits.kit_copy_list SET as_of = now()");
    fresh();
    let good = pass("movement.Quote");
    let (status, answer) = cell.send(&to, sent(&good)).await.unwrap();
    // Both programs have checked the pass, and the one behind acts for the person (`ARC-087`).
    // The stand-in counts and then knows nothing.
    assert_eq!(status, 404, "{answer}");
    assert_eq!(seen.load(Ordering::SeqCst), 1);

    // The service in front changes nothing, so a repeat goes on to the module that acts: only
    // there a pass counts once (`PRF-016`).
    fresh();
    assert_eq!(cell.send(&to, sent(&good)).await.unwrap().0, 404);
    assert_eq!(seen.load(Ordering::SeqCst), 2);

    // At the module behind, a program brings a person only by the table, and never with
    // signatures of staff.
    let straight = |from, signed| Sent {
        from: Part::home(from).unwrap(),
        signed,
        ..sent(&good)
    };
    fresh();
    let refused = [
        straight(Module::Transfers, None),
        straight(Module::Accounts, Some("a;b;c")),
    ];
    for one in refused {
        assert_eq!(cell.send(&behind_it, one).await.unwrap().0, 403);
    }
    let listed = straight(Module::Accounts, None);
    assert_eq!(cell.send(&behind_it, listed).await.unwrap().0, 404);
    assert_eq!(seen.load(Ordering::SeqCst), 3);
    let refused = books.ask(REFUSED);

    // A pass for another operation, and one over another content, end in front.
    let other = pass("movement.Get");
    let (status, _) = cell.send(&to, sent(&other)).await.unwrap();
    assert_eq!(status, 401);
    let changed = pass("movement.Quote");
    let changed = Sent {
        body: r#"{"n":11}"#,
        ..sent(&changed)
    };
    let (status, _) = cell.send(&to, changed).await.unwrap();
    assert_eq!(status, 401);
    // Without a person nothing goes further, also from the edge.
    let bare = Sent {
        pass: None,
        ..sent("")
    };
    let (status, _) = cell.send(&to, bare).await.unwrap();
    assert_eq!(status, 403);
    assert_eq!(seen.load(Ordering::SeqCst), 3);
    assert_eq!(books.ask(REFUSED), refused, "none of them was handed on");
}

// Verifies: ARC-087.
#[test]
fn a_service_hands_on_only_what_the_table_names() {
    use kit_request::{passes_on, passes_to};
    assert!(passes_to(Module::Accounts, Module::Movement));
    assert!(!passes_to(Module::Accounts, Module::Ledger));
    assert!(!passes_to(Module::Transfers, Module::Movement));
    assert!(passes_on(Module::Trust, "ops.ListViews"));
    assert!(!passes_on(Module::Trust, "ops.StartRun"));
}
