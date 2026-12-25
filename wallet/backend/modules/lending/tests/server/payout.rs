// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The payout: once, waited for while unknown, and a loan that is cancelled stays so.

use jiff::civil::date;
use lending::ports::Moved;
use serde_json::json;

use crate::fakes::completed;
use crate::world::{World, app};

/// An accepted offer, after the given change of what `movement` does.
async fn accepted(change: impl FnOnce(&World)) -> World {
    let world = World::staged("offered").await;
    change(&world);
    let request = json!({"applicationId": app(1), "contractHash": "0".repeat(64),
        "amount": {"currencyCode": "XAF", "minorUnits": "100000"}});
    world.keyed(1, "AcceptOffer", request).await.unwrap();
    world
}

fn state(world: &World) -> String {
    world.db.ask("SELECT state FROM lending.loan")
}

async fn tidy(world: &World) {
    world.module.tidy(&mut world.context()).await.unwrap();
}

// Verifies: LND-040, LND-042.
// Example: LND-042/a.
#[tokio::test]
async fn an_unknown_payout_waits_and_is_never_sent_again() {
    let world = accepted(|w| w.outside.get().answers = false).await;
    assert_eq!(state(&world), "disbursing");
    for _ in 0..3 {
        tidy(&world).await;
    }
    assert_eq!(state(&world), "disbursing");
    assert_eq!(world.count("lending.loan WHERE accrued_to IS NOT NULL"), 0);
    world.outside.get().answers = true;
    tidy(&world).await;
    tidy(&world).await;
    assert_eq!(state(&world), "active");
    let outside = world.outside.get();
    assert_eq!(outside.sent.len(), 1);
    assert_eq!(outside.sent[0].kind, "loan_disbursement");
    assert_eq!(outside.sent[0].account, crate::fakes::WALLET);
    assert_eq!(world.count("lending.kit_outbox"), 1);
}

// Verifies: LND-041.
// Example: LND-041/a.
#[tokio::test]
async fn a_failed_payout_cancels_the_loan_for_good() {
    let world = accepted(|w| w.outside.get().next = Moved::Ended("refused")).await;
    assert_eq!(state(&world), "cancelled");
    assert_eq!(
        world.count("lending.loan WHERE outstanding + interest_due = 0"),
        1
    );
    assert_eq!(world.count("lending.exposure WHERE state <> 'released'"), 0);
    assert_eq!(world.count("lending.kit_outbox"), 1);
    // A completion that arrives after the cancellation changes nothing.
    let loan = world.db.ask("SELECT id FROM lending.loan");
    world
        .outside
        .get()
        .movements
        .insert(loan.clone(), completed(date(2026, 12, 2)));
    let id = kit_ids::LoanId::parse(&loan).unwrap();
    let mut context = world.context();
    world.module.follow_payout(&mut context, id).await.unwrap();
    assert_eq!(state(&world), "cancelled");
    let back = "UPDATE lending.loan SET state = 'active'";
    assert!(world.by_the_module(back).contains("no such change"));
}

// Verifies: LND-043.
#[tokio::test]
async fn a_late_payout_moves_the_dates_and_costs_no_more() {
    let world = accepted(|w| w.outside.get().next = completed(date(2026, 12, 8))).await;
    assert_eq!(state(&world), "active");
    assert_eq!(
        world.db.ask("SELECT schedule->0->>'due' FROM lending.loan"),
        "2027-01-07"
    );
    assert_eq!(
        world.db.ask("SELECT accrued_to::text FROM lending.loan"),
        "2026-12-08"
    );
    let cost = "SELECT ((SELECT sum((r->>'principal')::bigint + (r->>'interest')::bigint \
        + (r->>'fees')::bigint) FROM jsonb_array_elements(schedule) AS r) - paid_out \
        <= total_cost)::text FROM lending.loan";
    assert_eq!(world.db.ask(cost), "true");
}
