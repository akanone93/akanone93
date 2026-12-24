// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Commission over the real database: it adds up, is taken back once, and debts are paid.

use kit_db::{Cause, Context, Tx};
use pricing_limits::{
    Calendar, CheckedCommission, CommissionBase, CommissionBooking, CommissionPlan, CommissionRule,
    CommissionShares, Condition, GiveBack, Payable, PricingError, Receiver, Taken, Tariff,
};

use crate::harness::migrated;
use crate::limits_database::write;
use crate::support::{allowed, at, code, currency, empty_place, facts, ppm, sent, units};
use crate::work::{NOON, module, movement_id};

fn plan() -> CheckedCommission {
    let parts = vec![
        (Receiver::Agent, ppm(500_000)),
        (Receiver::Assistant, ppm(300_000)),
        (Receiver::SuperAgent, ppm(200_000)),
    ];
    let shares = CommissionShares::Divided {
        total: Tariff::fixed(7),
        parts,
    };
    let plan = CommissionPlan {
        code: code("commission"),
        version: 1,
        effective_from: at("2027-01-01T00:00:00.000Z"),
        rules: vec![CommissionRule {
            code: code("cash_in"),
            currency: currency("XOF"),
            when: Condition::always(),
            base: CommissionBase::Amount,
            shares,
        }],
        withholding: Vec::new(),
        clawback: GiveBack::Full,
        same_pair_within: None,
    };
    CheckedCommission::check(plan, &[allowed("cash_in", "XOF", (1, 1_000))]).unwrap()
}

async fn book(context: &mut Context, number: u8) -> Result<Vec<Payable>, PricingError> {
    let (module, plan) = (&module(NOON), &plan());
    let calendar = &Calendar::new(empty_place().zone, 1).unwrap();
    let parties = [
        (Receiver::Agent, code("agent")),
        (Receiver::Assistant, code("assistant")),
        (Receiver::SuperAgent, code("super")),
    ];
    let facts = &facts("cash_in");
    let booking = &CommissionBooking {
        movement: movement_id(number),
        movement_type: code("cash_in"),
        amount: sent("XOF", 100),
        charges: units("XOF", 0),
        facts,
        parties: &parties,
        pair: None,
        at: at(NOON),
    };
    context
        .transaction_boxed(
            Cause::operation("pricing.BookCommission"),
            |tx: &mut Tx<'_>| Box::pin(module.book_commission(tx, plan, calendar, booking)),
        )
        .await
}

async fn back(context: &mut Context, number: u8, can: i64) -> Result<Vec<Taken>, PricingError> {
    let module = &module(NOON);
    let available = &[(Receiver::Agent, can)];
    context
        .transaction_boxed(
            Cause::operation("pricing.ReturnCommission"),
            |tx: &mut Tx<'_>| {
                Box::pin(module.take_back_commission(
                    tx,
                    movement_id(number),
                    movement_id(1),
                    sent("XOF", 100),
                    available,
                ))
            },
        )
        .await
}

// Verifies: PRL-010, PRL-011, PRL-012.
// Example: PRL-011/a.
// Example: PRL-012/a.
#[tokio::test]
async fn commission_adds_up_is_taken_back_once_and_the_rest_comes_from_later_commission() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let first = book(&mut context, 1).await.unwrap();
    let gross: Vec<i64> = first
        .iter()
        .map(|one| one.line.gross.minor_units())
        .collect();
    assert_eq!(gross, [4, 2, 1]);
    assert_eq!(book(&mut context, 1).await.unwrap(), first);
    let taken = back(&mut context, 9, 3).await.unwrap();
    assert_eq!(
        (taken[0].line.net, taken[0].now),
        (units("XOF", 4), units("XOF", 3))
    );
    assert_eq!(back(&mut context, 9, 3).await.unwrap(), taken);
    let again = back(&mut context, 8, 9).await;
    assert_eq!(again, Err(PricingError::Request { field: "refund" }));
    assert_eq!(db.ask("SELECT sum(owed) FROM pricing.debts"), "4");
    let next = book(&mut context, 2).await.unwrap();
    assert_eq!(next[0].to_debt, units("XOF", 1));
    assert_eq!(db.ask("SELECT sum(owed) FROM pricing.debts"), "0");
}

// Verifies: PRL-010, PRL-011, PRL-012.
#[tokio::test]
async fn the_database_refuses_commission_that_does_not_add_up_or_is_taken_twice() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    book(&mut context, 1).await.unwrap();
    let extra = "INSERT INTO pricing.commission_lines \
        (movement_id, receiver, party, gross, net, paid_to_debt) \
        SELECT movement_id, 'partner', 'x', 1, 1, 0 FROM pricing.commissions";
    assert!(
        write(&db, extra)
            .unwrap_err()
            .contains("commissions_add_up")
    );
    let twice = "INSERT INTO pricing.returns (return_id, movement_id, amount) \
        SELECT uuidv7(), movement_id, 101 FROM pricing.commissions";
    assert!(
        write(&db, twice)
            .unwrap_err()
            .contains("returns_within_amount")
    );
    let debt = "UPDATE pricing.debts SET owed = 50";
    assert!(write(&db, debt).unwrap_err().contains("42501"));
}
