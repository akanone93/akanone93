// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Rates and positions over the real database.

use kit_db::{Cause, Context, Tx};
use pricing_limits::{MidRate, NewRate, PricingError, PricingRefusal, TwoPeople, UsableRate};

use crate::harness::migrated;
use crate::limits_database::write;
use crate::support::{at, currency, ppm, units};
use crate::work::{NOON, module, movement_id};

const LATER: &str = "2027-01-10T12:20:00.000Z";

async fn add(context: &mut Context, mid: &str, read: &str) -> Result<bool, PricingError> {
    let module = &module(LATER);
    let rate = &NewRate {
        mid: MidRate::parse(currency("KWD"), currency("XOF"), mid).unwrap(),
        source: "connector",
        read_at: at(read),
        ends_at: at("2027-01-11T12:00:00.000Z"),
        max_jump: ppm(50_000),
        entered_by: None,
    };
    context
        .transaction_boxed(Cause::operation("pricing.EnterRate"), |tx: &mut Tx<'_>| {
            Box::pin(module.add_rate(tx, rate))
        })
        .await
}

async fn usable(context: &mut Context, time: &str) -> Result<UsableRate, PricingError> {
    let module = &module(time);
    context
        .transaction_boxed(Cause::operation("pricing.Calculate"), |tx: &mut Tx<'_>| {
            Box::pin(module.usable_rate(tx, currency("XOF"), currency("KWD"), 900_000))
        })
        .await
}

fn refused() -> Result<UsableRate, PricingError> {
    Err(PricingRefusal::RateNotAvailable.into())
}

// Verifies: PRL-020, PRL-021.
// Example: PRL-021/a.
#[tokio::test]
async fn a_missing_old_jumping_or_suspended_rate_refuses() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    assert_eq!(usable(&mut context, NOON).await, refused());
    assert_eq!(add(&mut context, "57.10", NOON).await, Ok(false));
    let first = usable(&mut context, NOON).await.unwrap();
    assert_eq!(first.mid.value_text(), "57.1");
    assert_eq!(
        usable(&mut context, "2027-01-10T12:15:00.001Z").await,
        refused()
    );
    assert_eq!(
        add(&mut context, "5.71", "2027-01-10T12:01:00.000Z").await,
        Ok(true)
    );
    assert_eq!(
        usable(&mut context, "2027-01-10T12:02:00.000Z").await,
        refused()
    );
    assert_eq!(
        add(&mut context, "57.20", "2027-01-10T12:03:00.000Z").await,
        Ok(false)
    );
    let next = usable(&mut context, "2027-01-10T12:04:00.000Z")
        .await
        .unwrap();
    assert_eq!(
        (
            first.mid.value_text().as_str(),
            next.mid.value_text().as_str()
        ),
        ("57.1", "57.2")
    );
    let module = &module(LATER);
    let done: Result<(), PricingError> = context
        .transaction_boxed(
            Cause::operation("pricing.SuspendPair"),
            |tx: &mut Tx<'_>| {
                Box::pin(module.suspend_pair(tx, currency("KWD"), currency("XOF"), "staff_a"))
            },
        )
        .await;
    done.unwrap();
    assert_eq!(
        usable(&mut context, "2027-01-10T12:04:00.000Z").await,
        refused()
    );
}

// Verifies: PRL-021, PRL-022.
#[tokio::test]
async fn only_two_people_make_a_waiting_rate_usable_and_no_rate_changes() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    add(&mut context, "57.10", NOON).await.unwrap();
    add(&mut context, "5.71", "2027-01-10T12:01:00.000Z")
        .await
        .unwrap();
    for statement in [
        "UPDATE pricing.rates SET mid = '1'",
        "UPDATE pricing.rates SET state = 'usable' WHERE state = 'waiting'",
    ] {
        let error = write(&db, statement).expect_err(statement);
        assert!(error.contains("rates_fixed"), "{error}");
    }
    let inverse = "INSERT INTO pricing.rate_pairs (base, quote) VALUES ('XOF', 'KWD')";
    assert!(write(&db, inverse).unwrap_err().contains("rate_pairs_once"));
    let waiting = db.ask("SELECT id FROM pricing.rates WHERE state = 'waiting'");
    let id = kit_db::RowId::new(
        u128::from_str_radix(&waiting.replace('-', ""), 16)
            .unwrap()
            .to_be_bytes(),
    );
    let module = &module(LATER);
    for (second, expected) in [("staff_a", false), ("staff_b", true)] {
        let people = TwoPeople {
            requested_by: "staff_a",
            confirmed_by: second,
        };
        let done: Result<(), PricingError> = context
            .transaction_boxed(
                Cause::operation("pricing.ConfirmRate"),
                |tx: &mut Tx<'_>| Box::pin(module.confirm_rate(tx, id, people)),
            )
            .await;
        assert_eq!(done.is_ok(), expected);
    }
    let rate = usable(&mut context, "2027-01-10T12:02:00.000Z")
        .await
        .unwrap();
    assert_eq!(rate.mid.value_text(), "5.71");
}

// Verifies: PRL-023.
#[tokio::test]
async fn the_open_position_counts_each_movement_once_and_names_what_is_above_the_limit() {
    let db = migrated().await;
    let mut context = db.context("part_core");
    let module = &module(NOON);
    let changes = &[units("XOF", -700), units("KWD", 100)];
    let limits = &[units("XOF", 500)];
    for _ in 0..2 {
        let above: Result<_, PricingError> = context
            .transaction_boxed(Cause::operation("pricing.Calculate"), |tx: &mut Tx<'_>| {
                Box::pin(module.record_position(tx, movement_id(1), changes, limits))
            })
            .await;
        assert_eq!(above, Ok(vec![units("XOF", -700)]));
    }
    let direct = "UPDATE pricing.positions SET units = 0";
    assert!(write(&db, direct).unwrap_err().contains("42501"));
}
