// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The comparison with the watch's books and the signatures that open the exits.

#![allow(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    clippy::unused_async_trait_impl,
    clippy::unused_self,
    clippy::format_collect,
    clippy::format_push_string,
    reason = "tests may stop"
)]

#[allow(dead_code, reason = "only a part of the old cell is used here")]
#[path = "support/books.rs"]
mod books;
#[allow(dead_code, reason = "only a part of the old cell is used here")]
#[path = "support/cell.rs"]
mod cell;
#[allow(dead_code, reason = "only a part of the new cell is used here")]
#[path = "support/newcell.rs"]
mod newcell;
#[allow(dead_code, reason = "only a part is used here")]
mod support;

use books::{Judged, Keys, books, signature};
use cell::{
    A, B, DATABASE, HOUSE, Memory, MovementType, Old, Phone, confirmation_of, keyring, movement_id,
    public, salary,
};
use newcell::{Cell, World};
use support::{CELL, connect, database, uuid};
use tokio_postgres::Client;
use wallet_recovery::compare::{compare, open_cell};
use wallet_recovery::exits::{compare_exit, is_open, open_exit, sign_exit};
use wallet_recovery::ports::Departure;
use wallet_recovery::replay::{LOCK, Rebuild};
use wallet_recovery::{Fault, MIGRATIONS};

const SARA: &str = "stf_01jv000000000000000000000a";
const DAWIT: &str = "stf_01jv000000000000000000000b";

struct Rebuilt {
    engine: Cell,
    world: World,
    state: Client,
    name: String,
}

/// The history: salary (1), two payments (2, 3) and one to a bank (4), replayed.
async fn rebuilt(damaged: bool) -> Rebuilt {
    let (phone, world, engine) = (Phone::new(), World::default(), Cell::default());
    let mut old = Old::new(Memory::default());
    salary(&mut old, &world);
    old.tx(&phone.pays(2, 500));
    // RCV-006/a: one proof is damaged on purpose.
    let mut third = phone.pays(3, 70);
    if damaged {
        let sealed = &mut third.last_mut().unwrap().2[1].1;
        sealed.replace_range(10..12, "00");
    }
    old.tx(&third);
    old.tx(&phone.sends_out(4, 900));
    let last = old.seal(CELL);
    let name = database(MIGRATIONS).await;
    let admin = connect("postgres", &name).await;
    admin
        .execute("INSERT INTO recovery.exit VALUES ('bank')", &[])
        .await
        .unwrap();
    let mut state = connect("wallet_recovery", &name).await;
    let (keys, public, databases) = (keyring(&phone), public(CELL), [DATABASE.to_owned()]);
    let rebuild = Rebuild {
        archive: &old.archive,
        public: &public,
        last_root: last,
        databases: &databases,
        new_cell: "cel_01jv0000000000000000000009",
        engine: &engine,
        outside: &world,
        keys: &keys,
        exits: &[],
        loss_accounts: &[],
        tracked: &[],
    };
    rebuild.replay(&mut state).await.unwrap();
    Rebuilt {
        engine,
        world,
        state,
        name,
    }
}

const ALL: [Judged; 4] = [
    (1, HOUSE, A, 100_000, "proven"),
    (2, A, B, 500, "proven"),
    (3, A, B, 70, "proven"),
    (4, A, HOUSE, 900, "proven"),
];

async fn compared(cell: &mut Rebuilt, judged: &[Judged]) -> Vec<String> {
    let mut client = connect("wallet_recovery", &books(judged).await).await;
    let found = compare(&mut client, &mut cell.state, &cell.engine).await;
    found.unwrap().into_iter().map(|d| d.subject).collect()
}

// Verifies: RCV-006.
// Example: RCV-006/a.
#[tokio::test]
async fn one_unit_or_one_damaged_proof_keeps_the_cell_closed() {
    let mut damaged = rebuilt(true).await;
    let shown = compared(&mut damaged, &ALL).await;
    let account = |n| format!("account:{}", uuid(n));
    let expected = [
        account(A),
        account(B),
        format!("movement:{}", movement_id(3)),
    ];
    assert_eq!(shown, expected);
    assert_eq!(open_cell(&damaged.state).await, Err(Fault::Closed));

    let mut whole = rebuilt(false).await;
    let replaying = connect("wallet_recovery", &whole.name).await;
    let hold = "SELECT pg_advisory_lock($1)";
    replaying.execute(hold, &[&LOCK]).await.unwrap();
    let mut watch = connect("wallet_recovery", &books(&ALL).await).await;
    let beside = compare(&mut watch, &mut whole.state, &whole.engine).await;
    assert_eq!(beside, Err(Fault::Busy), "not beside a replay");
    drop(replaying);
    assert_eq!(
        open_cell(&whole.state).await,
        Err(Fault::Closed),
        "not compared"
    );
    // One unit in the books of the watch.
    let mut one = ALL;
    one[1].3 = 501;
    assert_eq!(compared(&mut whole, &one).await, [account(A), account(B)]);
    assert_eq!(open_cell(&whole.state).await, Err(Fault::Closed));
    // A movement that the watch holds as false, and one that only the watch has.
    let mut false_one = ALL;
    false_one[2].4 = "false";
    assert_eq!(compared(&mut whole, &false_one).await.len(), 3);
    let extra = [ALL[0], ALL[1], ALL[2], ALL[3], (5, A, B, 1, "proven")];
    assert_eq!(compared(&mut whole, &extra).await.len(), 3);
    // Two missing movements that cancel out change no balance and are still seen.
    let there_and_back = [
        ALL[0],
        ALL[1],
        ALL[2],
        ALL[3],
        (5, A, B, 1, "proven"),
        (6, B, A, 1, "proven"),
    ];
    let shown = compared(&mut whole, &there_and_back).await;
    assert_eq!(shown.len(), 2, "{shown:?}");
    assert_eq!(compared(&mut whole, &ALL).await, Vec::<String>::new());
    open_cell(&whole.state).await.unwrap();
    open_cell(&whole.state).await.unwrap();
}

fn departure(reference: &str, movement: Option<u32>, amount: u64) -> Departure {
    Departure {
        reference: reference.into(),
        movement: movement.map(movement_id),
        amount,
        currency: "ETB".into(),
        to: confirmation_of(1, 4, MovementType::BankTransferOut).1,
        clearing: uuid(HOUSE),
    }
}

fn states(cell: &Rebuilt, all: Vec<Departure>) {
    cell.world.left.lock().unwrap().insert("bank".into(), all);
}

// Verifies: QLT-035.
#[tokio::test]
async fn an_exit_opens_only_with_two_different_staff_over_the_present_comparison() {
    let mut cell = rebuilt(false).await;
    states(&cell, vec![departure("b-1", Some(4), 900)]);
    let first = compare_exit(&cell.state, &cell.world, "bank")
        .await
        .unwrap();
    assert!(first.unexplained.is_empty(), "{:?}", first.lines);
    assert!(
        compare_exit(&cell.state, &cell.world, "nowhere")
            .await
            .is_err()
    );
    let sign = |who: &'static str, over: &[u8]| signature(who, over);
    let both = [(SARA, first.n), (DAWIT, first.n)];
    for (who, n) in both {
        let given = sign(who, &first.to_sign);
        sign_exit(&cell.state, &Keys, n, who, &given).await.unwrap();
    }
    // Before the cell is open no exit is.
    assert_eq!(open_exit(&cell.state, "bank").await, Err(Fault::Closed));
    assert_eq!(compared(&mut cell, &ALL).await, Vec::<String>::new());
    open_cell(&cell.state).await.unwrap();

    // Something else left since: the signatures were over another statement.
    states(
        &cell,
        vec![departure("b-1", Some(4), 900), departure("b-2", None, 50)],
    );
    let second = compare_exit(&cell.state, &cell.world, "bank")
        .await
        .unwrap();
    assert_eq!(second.unexplained, ["b-2"]);
    assert_eq!(open_exit(&cell.state, "bank").await, Err(Fault::Closed));
    for who in [SARA, DAWIT] {
        let given = sign(who, &second.to_sign);
        sign_exit(&cell.state, &Keys, second.n, who, &given)
            .await
            .unwrap();
    }
    // Two signatures do not open what nothing explains.
    assert_eq!(open_exit(&cell.state, "bank").await, Err(Fault::Closed));
    assert!(!is_open(&cell.state, "bank").await);

    states(&cell, vec![departure("b-1", Some(4), 900)]);
    let third = compare_exit(&cell.state, &cell.world, "bank")
        .await
        .unwrap();
    assert_ne!(third.n, first.n);
    let mine = sign(SARA, &third.to_sign);
    sign_exit(&cell.state, &Keys, third.n, SARA, &mine)
        .await
        .unwrap();
    assert_eq!(
        open_exit(&cell.state, "bank").await,
        Err(Fault::Closed),
        "one"
    );
    for (who, given) in [
        // The same person again, another's signature, an old signature, no staff ID.
        (SARA, mine.clone()),
        (DAWIT, mine.clone()),
        (DAWIT, sign(DAWIT, &second.to_sign)),
        ("sara", sign("sara", &third.to_sign)),
    ] {
        let again = sign_exit(&cell.state, &Keys, third.n, who, &given).await;
        assert_eq!(again, Err(Fault::Closed), "{who}");
    }
    assert_eq!(open_exit(&cell.state, "bank").await, Err(Fault::Closed));
    let other = sign(DAWIT, &third.to_sign);
    sign_exit(&cell.state, &Keys, third.n, DAWIT, &other)
        .await
        .unwrap();
    assert!(!is_open(&cell.state, "bank").await);
    open_exit(&cell.state, "bank").await.unwrap();
    assert!(is_open(&cell.state, "bank").await);
    // The same amount twice on one movement: the second has no proof.
    states(
        &cell,
        vec![
            departure("b-1", Some(4), 900),
            departure("b-3", Some(4), 900),
        ],
    );
    let twice = compare_exit(&cell.state, &cell.world, "bank")
        .await
        .unwrap();
    assert_eq!(twice.unexplained, ["b-3"]);
    states(
        &cell,
        vec![departure("b-1", Some(4), 900), departure("b-1", None, 9)],
    );
    let doubled = compare_exit(&cell.state, &cell.world, "bank").await;
    assert_eq!(doubled.err(), Some(Fault::Differs));
}

// Verifies: RCV-006, QLT-035.
#[tokio::test]
async fn the_database_refuses_to_open_what_was_not_compared_and_signed() {
    let cell = rebuilt(false).await;
    let client = connect("wallet_recovery", &cell.name).await;
    let ok = [
        "INSERT INTO recovery.comparison (differences) VALUES (0)",
        "INSERT INTO recovery.comparison (differences) VALUES (1)",
    ];
    for sql in ok {
        client.execute(sql, &[]).await.unwrap();
    }
    for sql in [
        "INSERT INTO recovery.cell_open (comparison) VALUES (1)",
        "INSERT INTO recovery.cell_open (comparison) VALUES (2)",
        "INSERT INTO recovery.exit VALUES ('mine')",
        "INSERT INTO recovery.exit_open VALUES ('bank', 1)",
        "UPDATE recovery.comparison SET differences = 0",
        "DELETE FROM recovery.comparison",
    ] {
        assert!(client.execute(sql, &[]).await.is_err(), "{sql}");
    }
    client.execute(ok[0], &[]).await.unwrap();
    client
        .execute(
            "INSERT INTO recovery.cell_open (comparison) VALUES (3)",
            &[],
        )
        .await
        .unwrap();
    let one = "INSERT INTO recovery.exit_comparison (exit, hash, unexplained) \
               VALUES ('bank', decode(repeat('00', 32), 'hex'), 0)";
    client.execute(one, &[]).await.unwrap();
    let signed = "INSERT INTO recovery.exit_signature VALUES (1, 'a', 'x')";
    client.execute(signed, &[]).await.unwrap();
    for sql in [
        "INSERT INTO recovery.exit_signature VALUES (1, 'a', 'y')",
        "INSERT INTO recovery.exit_signature VALUES (1, 'b', 'x')",
        "INSERT INTO recovery.exit_open VALUES ('bank', 1)",
        "DELETE FROM recovery.exit_signature",
        "UPDATE recovery.exit_signature SET staff = 'b'",
    ] {
        assert!(client.execute(sql, &[]).await.is_err(), "{sql}");
    }
}
