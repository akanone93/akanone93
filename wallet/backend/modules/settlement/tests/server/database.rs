// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the database refuses to the role of the module, one named case each.

use settlement::SettlementBatchDecision::Release;

use crate::world::{MERCHANT, PARTY, World, line};
use crate::{approve, paid_once, state};

/// Sets up a situation as the owner of the database, past the guards.
pub(crate) fn owner(world: &World, table: &str, statement: &str) {
    world.ask(&format!(
        "ALTER TABLE settlement.{table} DISABLE TRIGGER ALL; {statement}; \
         ALTER TABLE settlement.{table} ENABLE TRIGGER ALL"
    ));
}

fn refused(world: &World, statement: &str, why: &str) {
    let found = world.refused(statement);
    assert!(found.contains(why), "{statement}\n{found}");
}

fn payout(id: &str, attempt: u32, amount: i64, currency: &str, to: &str, at: &str) -> String {
    format!(
        "INSERT INTO settlement.payout (batch_id, attempt, amount, currency, pay_to, \
         destination_id, outcome) VALUES ('{id}', {attempt}, {amount}, '{currency}', '{to}', \
         '{at}', 'pending')"
    )
}

/// A batch of 500,000 that waits for people, with a warning.
async fn held(world: &World) -> String {
    world.parts.state().lines = vec![line(1, 500_000, 0, 0)];
    let id = world.cut().await.unwrap();
    assert_eq!(state(world, &id), "held");
    id
}

// Verifies: STL-020, STL-021.
#[tokio::test]
async fn no_rule_approves_above_the_step_or_with_a_warning() {
    let world = World::agreed(100, 0).await;
    let id = held(&world).await;
    let by_rule = format!(
        "UPDATE settlement.batch SET state = 'approved', decided_by = 'rule' WHERE id = '{id}'"
    );
    refused(&world, &by_rule, "does not go this way");
    let closed = format!("UPDATE settlement.batch SET state = 'closed' WHERE id = '{id}'");
    owner(&world, "batch", &closed);
    // A warning.
    refused(&world, &by_rule, "rule_is_enough");
    // Above the step.
    let small = format!(
        "UPDATE settlement.batch SET warnings = '{{}}', money_step = 499999 \
                         WHERE id = '{id}'"
    );
    owner(&world, "batch", &small);
    refused(&world, &by_rule, "rule_is_enough");
    let by_staff = format!(
        "UPDATE settlement.batch SET state = 'approved', decided_by = 'staff', \
         first_signer = 'a', second_signer = 'b' WHERE id = '{id}'"
    );
    refused(&world, &by_staff, "does not go this way");
    assert_eq!(state(&world, &id), "closed");
}

// Verifies: STL-021.
#[tokio::test]
async fn the_two_signers_are_two_and_neither_prepared_the_batch() {
    let world = World::agreed(100, 0).await;
    let id = held(&world).await;
    let sign = |a: &str, b: &str| {
        format!(
            "UPDATE settlement.batch SET state = 'approved', decided_by = 'staff', \
             first_signer = '{a}', second_signer = '{b}' WHERE id = '{id}'"
        )
    };
    refused(&world, &sign("a", "a"), "two_people");
    let prepared = format!("UPDATE settlement.batch SET prepared_by = 'p' WHERE id = '{id}'");
    owner(&world, "batch", &prepared);
    refused(&world, &sign("p", "b"), "two_people");
    refused(&world, &sign("a", "p"), "two_people");
    assert_eq!(state(&world, &id), "held");
}

// Verifies: STL-022, STL-023.
#[tokio::test]
async fn an_unknown_payout_is_neither_repeated_nor_held() {
    let world = World::agreed(100, 0).await;
    let id = held(&world).await;
    assert!(approve(&world, &id, 1, Release).await);
    world.parts.state().lose_answer = true;
    world.module.resume(&mut world.context()).await.unwrap();
    assert_eq!(state(&world, &id), "paying");
    let second = payout(&id, 2, 500_000, "ETB", "wallet", "wallet-1");
    refused(&world, &second, "next attempt");
    for to in ["held", "approved", "carried"] {
        let change = format!(
            "UPDATE settlement.batch SET state = '{to}', decided_by = NULL WHERE id = '{id}'"
        );
        refused(&world, &change, "does not go this way");
    }
    let drop = format!("UPDATE settlement.payout SET movement_id = 'x' WHERE batch_id = '{id}'");
    owner(&world, "payout", &drop);
    refused(
        &world,
        &format!(
            "UPDATE settlement.payout SET movement_id = 'y' \
                              WHERE batch_id = '{id}'"
        ),
        "do not change",
    );
    // Even a batch that was set back cannot be paid while its payout is open.
    let failed = format!("UPDATE settlement.batch SET state = 'failed' WHERE id = '{id}'");
    owner(&world, "batch", &failed);
    let again = format!("UPDATE settlement.batch SET state = 'approved' WHERE id = '{id}'");
    refused(&world, &again, "has not failed");
    let approved = format!("UPDATE settlement.batch SET state = 'approved' WHERE id = '{id}'");
    owner(&world, "batch", &approved);
    refused(&world, &second, "next attempt");
}

// Verifies: STL-003, STL-022.
#[tokio::test]
async fn a_payout_has_the_amount_currency_and_destination_of_its_batch() {
    let world = World::agreed(100, 0).await;
    let id = held(&world).await;
    assert!(approve(&world, &id, 1, Release).await);
    let wrong = [
        payout(&id, 1, 500_001, "ETB", "wallet", "wallet-1"),
        payout(&id, 1, 500_000, "USD", "wallet", "wallet-1"),
        payout(&id, 2, 500_000, "ETB", "wallet", "wallet-1"),
    ];
    for statement in wrong {
        refused(&world, &statement, "next attempt");
    }
    for (to, at) in [("wallet", "wallet-2"), ("account", "wallet-1")] {
        let statement = payout(&id, 1, 500_000, "ETB", to, at);
        refused(&world, &statement, "destination of its batch");
    }
    assert_eq!(world.ask("SELECT count(*) FROM settlement.payout"), "0");
}

// Verifies: STL-003, STL-025.
#[tokio::test]
async fn an_account_payout_goes_only_to_a_registered_account_in_use() {
    let world = World::new().await;
    let mut agreed = crate::world::agreement(100, 0);
    (agreed.to_wallet, agreed.destination_id) = (false, None);
    let mut context = world.context();
    let stored = world.module.put_agreement(&mut context, &agreed).await;
    assert_eq!(stored.unwrap(), Ok(1));
    let id = held(&world).await;
    assert!(approve(&world, &id, 1, Release).await);
    let account = |counterparty: &str, at: &str, party: &str, ended: bool, returned: bool| {
        let row = format!(
            "INSERT INTO settlement.payout_account (cause_id, counterparty, destination_id, \
             party_id, ended, returned) VALUES (gen_random_uuid(), '{counterparty}', '{at}', \
             '{party}', {ended}, {returned})"
        );
        owner(&world, "payout_account", &row);
    };
    account("mer_other", "other", PARTY, false, false);
    account(MERCHANT, "stranger", "pty_other", false, false);
    account(MERCHANT, "ended", PARTY, true, false);
    account(MERCHANT, "returned", PARTY, false, true);
    account(MERCHANT, "good", PARTY, false, false);
    for at in ["unknown", "other", "stranger", "ended", "returned"] {
        let statement = payout(&id, 1, 500_000, "ETB", "account", at);
        refused(&world, &statement, "destination of its batch");
    }
    let to_wallet = payout(&id, 1, 500_000, "ETB", "wallet", "wallet-1");
    refused(&world, &to_wallet, "destination of its batch");
    refused(
        &world,
        "UPDATE settlement.payout_account SET party_id = 'x'",
        "stays with",
    );
    // A payout at once carries the account that was confirmed: no other one.
    let confirmed = format!(
        "UPDATE settlement.batch SET kind = 'instant', pay_to = 'account', \
         destination_id = 'confirmed' WHERE id = '{id}'"
    );
    owner(&world, "batch", &confirmed);
    let other = payout(&id, 1, 500_000, "ETB", "account", "good");
    refused(&world, &other, "destination of its batch");
}

// Verifies: STL-010, STL-013.
#[tokio::test]
async fn nothing_of_a_cut_off_is_changed_removed_or_released_twice() {
    let world = World::agreed(100, 100_000).await;
    let id = paid_once(&world).await;
    let sum = format!("UPDATE settlement.batch SET gross = gross + 1 WHERE id = '{id}'");
    refused(&world, &sum, "finished batch");
    world.parts.state().money_step = Some(1);
    world.parts.state().lines.push(line(2, 1_000, 0, 0));
    let next = world.cut().await.unwrap();
    let sum = format!("UPDATE settlement.batch SET payout = payout + 1 WHERE id = '{next}'");
    refused(&world, &sum, "fixed at its cut-off");
    let twice = "INSERT INTO settlement.batch_line (batch_id, account_id, account_seq, \
                 movement_id, kind, reference, gross, fee, tax, net) SELECT id, account_id, 1, \
                 'm', 'payment', 'r', 1, 0, 0, 1 FROM settlement.batch WHERE state = 'open'";
    refused(&world, twice, "only the open batch");
    let gap = "INSERT INTO settlement.batch (id, number, counterparty, currency, agreement_id, \
               agreement_version, party_id, account_id, seq_from, seq_to, state) SELECT \
               'stb_01m8qedc00e008000000000009', number + 1, counterparty, currency, \
               agreement_id, agreement_version, party_id, account_id, seq_from + 5, \
               seq_from + 4, 'open' FROM settlement.batch WHERE state = 'open'";
    refused(&world, gap, "without gap or overlap");
    let shift = "UPDATE settlement.batch SET seq_from = seq_from + 1 WHERE state = 'open'";
    refused(&world, shift, "fixed at its cut-off");
    for table in ["batch", "payout", "batch_line", "reserve_item"] {
        let found = world.refused(&format!("DELETE FROM settlement.{table}"));
        assert!(
            found.contains("permission denied") || found.contains("stays"),
            "{table}: {found}"
        );
    }
    world.parts.state().today = "2027-12-01".to_owned();
    world.cut().await.unwrap();
    let again = "UPDATE settlement.reserve_item SET released_in = batch_id \
                 WHERE released_in IS NOT NULL";
    refused(&world, again, "released once");
}
