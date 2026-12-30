// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The database itself refuses a change of data without a fitting cause.

use kit_db::{Cause, Constraint, DbError, Digest, ProofClass, Tx};

use crate::harness::{context, id, migrated};
use crate::sample::{
    AddItem, AddItemWithCause, AddKey, AddMove, ChangeItem, FindItem, LockItems, RemoveKey,
};

const OPEN: &str = "SELECT kit.open_cause('by-hand', sha256('a'), 'sample.ByHand',
    '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
const ADD: &str = "INSERT INTO sample.items (id, label, amount) VALUES (uuidv7(), 'x', 1)";

// Verifies: PRF-011.
#[tokio::test]
async fn a_change_without_a_cause_is_refused_for_every_role() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let add = async |tx: &mut Tx<'_>| {
        tx.run::<AddKey>((id(1),)).await?;
        tx.run::<AddItem>((id(1), "a", 1)).await
    };
    let added = ctx.transaction(Cause::operation("sample.Add"), add).await;
    assert_eq!(added, Ok::<_, DbError>(1));

    let without = [
        ADD,
        "UPDATE sample.items SET amount = 5",
        "DELETE FROM sample.keys",
        "INSERT INTO sample.events (id, subject) SELECT id, id FROM sample.items",
        "COPY sample.keys (id) FROM PROGRAM 'echo 00000000-0000-7000-8000-000000000001'",
    ];
    for statement in without {
        if !statement.starts_with("COPY") {
            let answer = database.psql("part_one", &["SET ROLE sample_write", statement]);
            assert!(answer.unwrap_err().contains("WC001"), "module: {statement}");
            let answer = database.psql("wallet_owner", &[statement]);
            assert!(answer.unwrap_err().contains("WC001"), "owner: {statement}");
        }
        let silent = ["SET session_replication_role = replica", statement];
        let answer = database.psql("postgres", &silent);
        assert!(
            answer.unwrap_err().contains("WC001"),
            "administrator: {statement}"
        );
    }
    assert_eq!(
        database.ask("SELECT count(*), sum(amount) FROM sample.items"),
        "1|1"
    );
}

// Verifies: PRF-011.
#[tokio::test]
async fn a_cause_ends_with_its_transaction() {
    let database = migrated().await;
    let by_hand = ["BEGIN", OPEN, "SET LOCAL ROLE sample_write", ADD, "COMMIT"];
    assert!(database.psql("part_one", &by_hand).is_ok());
    let later = ["BEGIN", OPEN, "COMMIT", "SET ROLE sample_write", ADD];
    assert!(
        database
            .psql("part_one", &later)
            .unwrap_err()
            .contains("WC001")
    );
    let taken_back = [
        "BEGIN",
        "SAVEPOINT before",
        OPEN,
        "ROLLBACK TO before",
        "SET LOCAL ROLE sample_write",
        ADD,
    ];
    assert!(
        database
            .psql("part_one", &taken_back)
            .unwrap_err()
            .contains("WC001")
    );
    assert_eq!(database.ask("SELECT count(*) FROM sample.items"), "1");
}

// Verifies: PRF-011.
#[tokio::test]
async fn a_row_cannot_name_the_cause_of_another_transaction() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let first = ctx
        .transaction(Cause::operation("sample.Add"), async |tx| {
            tx.run::<AddItem>((id(1), "a", 1)).await?;
            let own = tx.cause();
            tx.run::<AddItemWithCause>((id(2), "b", 1, own)).await?;
            Ok::<_, DbError>(own)
        })
        .await
        .unwrap();
    for foreign in [first, id(9)] {
        let add =
            async |tx: &mut Tx<'_>| tx.run::<AddItemWithCause>((id(3), "c", 1, foreign)).await;
        let refused = ctx.transaction(Cause::operation("sample.Add"), add).await;
        assert_eq!(refused, Err(DbError::WrongCause));
    }
    let foreign = "UPDATE sample.items SET cause_id = uuidv7()";
    let by_hand = ["BEGIN", OPEN, "SET LOCAL ROLE sample_write", foreign];
    assert!(
        database
            .psql("part_one", &by_hand)
            .unwrap_err()
            .contains("WC002")
    );
}

// Verifies: PRF-011.
#[tokio::test]
async fn causes_cannot_be_written_or_counted_by_hand() {
    let database = migrated().await;
    let refused = |statements: &[&str], code: &str| {
        let answer = database.psql("part_one", statements).unwrap_err();
        assert!(answer.contains(code), "{statements:?}: {answer}");
    };
    refused(&["BEGIN", OPEN, OPEN], "causes_one_per_transaction");
    refused(&["SET ROLE sample_write", OPEN], "42501");
    refused(&["SET ROLE sample_read", OPEN], "42501");
    refused(&["SELECT id FROM kit.causes"], "42501");
    refused(&["INSERT INTO kit.causes (op) VALUES ('a.b')"], "42501");
    refused(
        &["INSERT INTO kit.changes (relation) VALUES ('a.b')"],
        "42501",
    );
    refused(&["SELECT kit.current_cause()"], "42501");
    refused(&["SELECT kit.keep('sample.items', 'state')"], "42501");
    refused(&["SELECT kit.add_module('mine')"], "42501");
}

// Verifies: PRF-011, ARC-020.
#[tokio::test]
async fn a_cause_says_who_changed_what_with_which_program_and_evidence() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let evidence = Digest::new([3; 32]);
    let cause = Cause::operation("movement.Submit").with_proof(ProofClass::Person, evidence);
    let add = async |tx: &mut Tx<'_>| tx.run::<AddItem>((id(1), "a", 1)).await;
    assert_eq!(ctx.transaction(cause, add).await, Ok::<_, DbError>(1));
    let row = database.ask(
        "SELECT c.part, c.instance, c.op, c.principal, c.proof_class, c.proof_hash = decode(repeat('03', 32), 'hex'),
            c.build = decode(repeat('09', 32), 'hex'), c.trace = decode(repeat('07', 16), 'hex'),
            c.request = decode(repeat('08', 32), 'hex'), c.at <= now()
        FROM kit.causes c JOIN sample.items i ON i.cause_id = c.id",
    );
    assert_eq!(
        row,
        "part_one|test-1|movement.Submit|pty_tester|person|t|t|t|t|t"
    );
}

// Verifies: PRF-011.
#[tokio::test]
async fn a_cause_with_an_unknown_form_is_refused() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    for name in [
        "",
        "submit",
        "Movement.Submit",
        "movement.",
        "movement.Submit; x",
        "a.b c",
    ] {
        let work = async |_: &mut Tx<'_>| Ok::<_, DbError>(());
        let refused = ctx.transaction(Cause::operation(name), work).await;
        let expected = DbError::Refused {
            kind: Constraint::Check,
            name: "causes_op_check".to_owned(),
        };
        assert_eq!(refused, Err(expected), "{name}");
    }
}

// Verifies: PRF-011, ARC-020.
#[tokio::test]
async fn every_row_fits_its_cause_and_the_database_has_counted_it() {
    let database = migrated().await;
    let kept = database.open("part_one");
    let mut ctx = context(&kept);
    let add = async |tx: &mut Tx<'_>| {
        for number in 1..=3 {
            tx.run::<AddItem>((id(number), &format!("item {number}"), 10))
                .await?;
        }
        tx.run::<AddMove>((id(1), id(1), 1)).await?;
        tx.run::<AddKey>((id(1),)).await
    };
    assert_eq!(
        ctx.transaction(Cause::job("sample.fill"), add).await,
        Ok::<_, DbError>(1)
    );
    let change = async |tx: &mut Tx<'_>| {
        tx.lock::<LockItems>(&[id(1), id(2)]).await?;
        tx.run::<ChangeItem>((id(1), 1)).await?;
        tx.run::<ChangeItem>((id(2), 1)).await?;
        tx.run::<ChangeItem>((id(9), 1)).await?;
        tx.run::<RemoveKey>((id(1),)).await?;
        let row = tx.optional::<FindItem>((id(1),)).await?;
        assert_eq!(row, Some(("item 1".to_owned(), 11, tx.cause())));
        Ok::<_, DbError>(())
    };
    assert_eq!(
        ctx.transaction(Cause::event("sample.filled"), change).await,
        Ok(())
    );

    let counted = database.ask(
        "SELECT string_agg(t.line, ' ' ORDER BY t.line) FROM (
            SELECT format('%s:%s:%s/%s/%s', c.op, d.relation, sum(d.added), sum(d.changed),
                sum(d.removed)) AS line
            FROM kit.changes d JOIN kit.causes c ON c.id = d.cause_id
            WHERE d.relation LIKE 'sample.%' GROUP BY c.op, d.relation) t",
    );
    assert_eq!(
        counted,
        "sample.fill:sample.items:3/0/0 sample.fill:sample.keys:1/0/0 \
         sample.fill:sample.moves:1/0/0 sample.filled:sample.items:0/2/0 \
         sample.filled:sample.keys:0/0/1"
    );
    let misfits = database.ask(
        "SELECT count(*) FROM sample.items i LEFT JOIN kit.causes c ON c.id = i.cause_id
        WHERE c.id IS NULL OR c.xid::xid <> i.xmin",
    );
    assert_eq!(misfits, "0");
}
