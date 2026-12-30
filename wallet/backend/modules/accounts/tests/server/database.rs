// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the database itself refuses to the role of the module.

use accounts::*;
use kit_contract::testing::PERSON;

use crate::world::*;

const RELATION: &str = "rel_01m8qedc00e008000000000001";
const SECOND_WALLET: &str = "wal_01m8qedc00e008000000000002";

// Verifies: ACC-002, ACC-022, ACC-031, ACC-038.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_refuses_what_would_change_history_or_rights() {
    let world = World::new().await;
    world.wallet().await;
    world
        .seen(
            WALLET,
            &[item("line_1", Some(1), AccountEntryState::Completed)],
        )
        .await;
    world
        .held(
            PERSON,
            SECOND_WALLET,
            AccountKind::Wallet,
            "XAF",
            AccountRight::Viewer,
            Some(RELATION),
        )
        .await;
    world.ended(RELATION).await;
    let insert = |link: &str, taken: &str, movement: &str| {
        format!(
            "INSERT INTO accounts.entry (id, link, movement_id, source_ref, direction, amount, \
             state, type, taken_over, source_system, booked_at, created_at, sort_at) SELECT \
             gen_random_uuid(), {link}, {movement}, 'x' || gen_random_uuid(), 'in', 1, \
             'completed', 't', {taken}, CASE WHEN {taken} THEN 'old' END, now(), now(), now()"
        )
    };
    let link = "(SELECT row_id FROM accounts.link WHERE status = 'active')";
    world.as_role(&insert(link, "true", "NULL")).unwrap();
    let cases: Vec<(String, &str)> = vec![
        (
            "UPDATE accounts.link SET party_id = 'pty_x'".into(),
            "cannot change so",
        ),
        (
            "UPDATE accounts.link SET currency = 'USD'".into(),
            "cannot change so",
        ),
        (
            "UPDATE accounts.link SET held_as = 'owner' WHERE relation_ref IS NOT NULL".into(),
            "cannot change so",
        ),
        (
            "UPDATE accounts.link SET status = 'active' WHERE status = 'removed'".into(),
            "cannot change so",
        ),
        ("DELETE FROM accounts.link".into(), "permission denied"),
        (
            "UPDATE accounts.link SET available = 0".into(),
            "violates check",
        ),
        (
            format!(
                "INSERT INTO accounts.link (row_id, party_id, id, kind, ref, held_as, \
                 relation_ref, currency, complete_to) VALUES (gen_random_uuid(), 'p', 'i', \
                 'wallet', 'i', 'viewer', '{RELATION}', 'XAF', now())"
            ),
            "the relation has ended",
        ),
        (
            "DELETE FROM accounts.ended_relation".into(),
            "permission denied",
        ),
        (
            "UPDATE accounts.entry SET state = 'pending' WHERE NOT taken_over".into(),
            "cannot change so",
        ),
        (
            "UPDATE accounts.entry SET amount = 1 WHERE NOT taken_over".into(),
            "cannot change so",
        ),
        (
            "UPDATE accounts.entry SET movement_id = 'mov_x' WHERE NOT taken_over".into(),
            "cannot change so",
        ),
        (
            "UPDATE accounts.entry SET category = 'x' WHERE taken_over".into(),
            "cannot change so",
        ),
        (insert(link, "true", "'mov_y'"), "violates check"),
        (
            format!(
                "{} FROM accounts.link LIMIT 1",
                insert(link, "false", "NULL").replace("'in', 1", "'in', -1")
            ),
            "violates check",
        ),
    ];
    for (statement, why) in cases {
        let error = world.as_role(&statement).unwrap_err();
        assert!(error.contains(why), "{statement}: {error}");
    }
}

// Verifies: ACC-043, ACC-045.
#[tokio::test(flavor = "multi_thread")]
async fn a_document_that_was_issued_cannot_be_changed() {
    let world = World::new().await;
    world
        .as_role(
            "INSERT INTO accounts.document (id, kind, party_id, account_id, language, format, \
             content, token_hash, token_sealed, short_code, created_at) VALUES ('rpt_x', \
             'receipt', 'p', 'a', 'en', 'pdf', '{}', sha256('t'), 'x', '0123456789', now())",
        )
        .unwrap();
    for statement in [
        "UPDATE accounts.document SET content = '{\"amount\": 1}'",
        "UPDATE accounts.document SET party_id = 'q'",
        "DELETE FROM accounts.document",
    ] {
        let error = world.as_role(statement).unwrap_err();
        assert!(error.contains("permission denied"), "{statement}: {error}");
    }
}

// Verifies: ACC-014, ACC-031.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_keeps_a_limited_source_limited() {
    let world = World::new().await;
    world.wallet().await;
    world
        .status(AccountKind::Wallet, WALLET, Some("DORM"), 10)
        .await;
    let active = "status = 'active', reason_class = NULL, next_step = NULL, limited_at = NULL";
    let cases = [
        (
            format!("UPDATE accounts.link SET {active}"),
            "the source of this link is limited",
        ),
        (
            "INSERT INTO accounts.link (row_id, party_id, id, kind, ref, held_as, currency, \
             complete_to) SELECT gen_random_uuid(), 'p', id, kind, ref, 'viewer', currency, \
             now() FROM accounts.link"
                .to_owned(),
            "the source of this link is limited",
        ),
        (
            format!("UPDATE accounts.source SET {active}"),
            "an older or weaker status",
        ),
        (
            "UPDATE accounts.source SET status_at = status_at - interval '1 second'".to_owned(),
            "an older or weaker status",
        ),
        (
            "UPDATE accounts.source SET ref = 'other'".to_owned(),
            "an older or weaker status",
        ),
        (
            "DELETE FROM accounts.source".to_owned(),
            "permission denied",
        ),
    ];
    for (statement, why) in cases {
        let error = world.as_role(&statement).unwrap_err();
        assert!(error.contains(why), "{statement}: {error}");
    }
}

// Verifies: ACC-032.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_keeps_the_place_of_a_settled_entry() {
    let world = World::new().await;
    world.wallet().await;
    let done = item("line_1", Some(1), AccountEntryState::Completed);
    world.seen(WALLET, &[done]).await;
    for column in ["sort_at", "created_at"] {
        let change = format!("UPDATE accounts.entry SET {column} = now() + interval '1 day'");
        let error = world.as_role(&change).unwrap_err();
        assert!(error.contains("cannot change so"), "{column}: {error}");
    }
    // The numbers that page marks rest on are the database's own.
    let numbers = "SELECT first_no || '.' || coalesce(settled_no, 0) FROM accounts.entry";
    let before = world.db.ask(numbers);
    world
        .as_role("UPDATE accounts.entry SET first_no = 1000, settled_no = 1000")
        .unwrap();
    assert_eq!(world.db.ask(numbers), before);
}
