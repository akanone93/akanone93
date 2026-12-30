// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the database refuses to the role of the module itself.

use crate::harness::{TestDb, migrated};
use crate::support::{empty_place, limit, movement, rules, units};
use crate::work::{NOON, movement_id, reserve};
use pricing_limits::{Period, Reserved};

const CAUSE: &str = "SELECT kit.open_cause('test-1', decode(repeat('09', 32), 'hex'), 'pricing.Test', \
    decode(repeat('07', 16), 'hex'), decode(repeat('08', 32), 'hex'), 'pty_tester', NULL, NULL)";

/// Runs a statement as the module would, under a cause, and returns the answer of the server.
pub(crate) fn write(db: &TestDb<'_>, statement: &str) -> Result<String, String> {
    let role = "SET ROLE pricing_write";
    db.psql("part_core", &["BEGIN", CAUSE, role, statement, "COMMIT"])
}

fn refusal(db: &TestDb<'_>, statement: &str) -> String {
    let error = write(db, statement).expect_err(statement);
    let known = [
        "42501",
        "entries_within_maximum",
        "entries_open_reservation",
        "reservations_order",
        "entries_fit_counter",
        "entries_in_period",
        "WC003",
    ];
    let found = known.iter().find(|name| error.contains(**name));
    (*found.unwrap_or_else(|| panic!("{error}"))).to_owned()
}

// Verifies: PRL-032, PRL-033.
#[tokio::test]
async fn the_role_of_the_module_cannot_get_around_a_counter() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let rules = rules(vec![limit("day", Period::Day, 1_000)], empty_place());
    let request = movement("p2p_transfer", units("XOF", 600), NOON);
    let first = reserve(&mut context, &rules, &request, movement_id(1), None).await;
    assert_eq!(first, Ok(Reserved::Yes));
    let no_right = [
        "UPDATE pricing.counters SET used = 1",
        "UPDATE pricing.counters SET counted_from = now()",
        "UPDATE pricing.counters SET limit_code = 'other'",
        "UPDATE pricing.counters SET reserved = 0",
        "UPDATE pricing.entries SET amount = 0",
        "DELETE FROM pricing.entries",
        "DELETE FROM pricing.counters",
        "TRUNCATE pricing.reservations",
        "UPDATE pricing.reservations SET at = now()",
        "INSERT INTO pricing.counters (limit_code, scope, scope_value, measure, currency, period, \
            period_end, used) VALUES ('x', 'party', 'x', 'amount', 'XOF', 'day', now(), 5)",
        "INSERT INTO pricing.reservations (movement_id, movement_type, sent, sent_currency, \
            received, received_currency, at, state) \
            VALUES (uuidv7(), 'x', 1, 'XOF', 1, 'XOF', now(), 'confirmed')",
    ];
    for statement in no_right {
        assert_eq!(refusal(&db, statement), "42501", "{statement}");
    }
    let state = "UPDATE pricing.reservations SET state = 'returned'";
    assert_eq!(refusal(&db, state), "reservations_order");
}

fn entry(amount: i64, maximum: i64, at: &str, balance: &str) -> String {
    let id = "00000000-0000-7000-8000-0000000000aa";
    format!(
        "DO $$ BEGIN \
         INSERT INTO pricing.reservations (movement_id, movement_type, sent, sent_currency, \
         received, received_currency, at) VALUES ('{id}', 'x', 1, 'XOF', 1, 'XOF', '{at}'); \
         INSERT INTO pricing.entries (movement_id, counter_id, amount, maximum, balance, frees, at) \
         SELECT '{id}', id, {amount}, {maximum}, {balance}, true, '{at}' FROM pricing.counters; \
         END $$"
    )
}

// Verifies: PRL-033.
#[tokio::test]
async fn the_database_refuses_an_entry_that_does_not_fit() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let rules = rules(vec![limit("day", Period::Day, 1_000)], empty_place());
    let request = movement("p2p_transfer", units("XOF", 600), NOON);
    let first = reserve(&mut context, &rules, &request, movement_id(1), None).await;
    assert_eq!(first, Ok(Reserved::Yes));
    assert_eq!(
        refusal(&db, &entry(401, 1_000, NOON, "NULL")),
        "entries_within_maximum"
    );
    let tomorrow = "2027-01-10T18:15:00.000Z";
    assert_eq!(
        refusal(&db, &entry(1, 1_000, tomorrow, "NULL")),
        "entries_in_period"
    );
    assert_eq!(
        refusal(&db, &entry(1, 1_000, NOON, "0")),
        "entries_fit_counter"
    );
    let settled = "UPDATE pricing.reservations SET state = 'confirmed'";
    write(&db, settled).unwrap();
    let late = "INSERT INTO pricing.entries (movement_id, counter_id, amount, frees, at) \
        SELECT r.movement_id, c.id, 1, true, r.at FROM pricing.reservations AS r, pricing.counters AS c";
    assert_eq!(refusal(&db, late), "entries_open_reservation");
    write(&db, &entry(400, 1_000, NOON, "NULL")).unwrap();
    assert_eq!(
        db.ask("SELECT used, reserved FROM pricing.counters"),
        "600|400"
    );
}
