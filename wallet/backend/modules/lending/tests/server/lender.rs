// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Loans that a lender keeps: one creation, no payout before its answer, and copies that say
//! how old they are.

use std::sync::Arc;

use jiff::civil::date;
use lending::ports::{Copy, Made, Moved};
use serde_json::{Value, json};

use crate::fakes::{completed, copy, made};
use crate::flows::{Step, everywhere};
use crate::world::{World, app, customer};

const LOAN: &str = "lon_01m8qedc00e008000000000001";

fn acceptance() -> Value {
    json!({"applicationId": app(1), "contractHash": "0".repeat(64),
        "amount": {"currencyCode": "XAF", "minorUnits": "100000"}})
}

/// An accepted offer of a lender, after the given change of what it does.
async fn accepted(change: impl FnOnce(&World)) -> World {
    let world = World::staged("offered").await;
    world.outside.change_terms(|terms| terms.connected = true);
    change(&world);
    world.keyed(1, "AcceptOffer", acceptance()).await.unwrap();
    world
}

fn state(world: &World) -> String {
    world.db.ask("SELECT state FROM lending.loan")
}

async fn tidy(world: &World) {
    world.module.tidy(&mut world.context()).await.unwrap();
}

// Verifies: LND-152.
#[tokio::test]
async fn an_unclear_creation_is_asked_about_and_never_sent_again() {
    // No answer, not decided yet, and a creation that says it never went out.
    for first in [None, Some(Made::Pending), Some(Made::NeverReceived)] {
        let world = accepted(|w| w.outside.get().creates = first).await;
        for _ in 0..3 {
            tidy(&world).await;
            assert_eq!(state(&world), "disbursing");
        }
        assert_eq!(world.outside.get().sent.len(), 0);
        let early = "UPDATE lending.loan SET state = 'active', disbursed_on = '2026-12-01'";
        assert!(world.by_the_module(early).contains("has not answered"));
        let given_up = "UPDATE lending.loan SET state = 'cancelled'";
        assert!(world.by_the_module(given_up).contains("has not answered"));
        world.outside.get().made = Some(made(&[60_000, 40_000]));
        tidy(&world).await;
        tidy(&world).await;
        assert_eq!(state(&world), "active");
        // The schedule is that of the lender.
        let first = "SELECT schedule->0->>'principal' FROM lending.loan";
        assert_eq!(world.db.ask(first), "60000");
        let outside = world.outside.get();
        assert_eq!((outside.creations.len(), outside.sent.len()), (1, 1));
        assert_eq!(outside.creations[0].amount.minor_units(), 100_000);
        assert!(outside.creations[0].approval.is_some());
        drop(outside);
        for change in [
            "sent = false",
            "state = 'waiting', provider_ref = NULL, lines = NULL",
            "provider_ref = 'lender-2'",
        ] {
            let change = format!("UPDATE lending.creation SET {change}");
            assert!(world.by_the_module(&change).contains("stays"), "{change}");
        }
    }
}

// Verifies: LND-152.
#[tokio::test]
async fn a_loan_that_the_lender_does_not_make_ends_without_money() {
    for (answer, code) in [
        (Made::Refused, "refused"),
        (Made::NeverReceived, "never_received"),
    ] {
        let world = accepted(|w| {
            w.outside.get().creates = None;
            w.outside.get().made = Some(answer);
        })
        .await;
        tidy(&world).await;
        tidy(&world).await;
        let end = "SELECT state || ' ' || failure_code FROM lending.loan";
        assert_eq!(world.db.ask(end), format!("cancelled {code}"));
        assert_eq!(world.count("lending.exposure WHERE state <> 'released'"), 0);
        assert_eq!(world.count("lending.kit_outbox"), 1);
        let outside = world.outside.get();
        assert_eq!((outside.creations.len(), outside.sent.len()), (1, 0));
    }
}

// Verifies: LND-152.
#[tokio::test]
async fn another_loan_than_the_signed_one_is_not_paid_out() {
    let dearer = |lines: usize| match made(&vec![100_000 / 4; lines]) {
        Made::Created {
            reference,
            mut instalments,
        } => {
            instalments[0].interest = 90_000;
            Made::Created {
                reference,
                instalments,
            }
        }
        other => other,
    };
    let mut nameless = made(&[50_000, 50_000]);
    if let Made::Created { reference, .. } = &mut nameless {
        reference.clear();
    }
    let others = [
        made(&[50_000, 40_000]),
        made(&[150_000, -50_000]),
        made(&[]),
        dearer(4),
        nameless,
    ];
    for other in others {
        let world = accepted(|w| w.outside.get().creates = Some(other.clone())).await;
        world.outside.get().made = Some(other.clone());
        tidy(&world).await;
        assert_eq!(state(&world), "disbursing", "{other:?}");
        let outside = world.outside.get();
        assert_eq!(outside.signals[0].0, "lending.lenderTermsDiffer");
        assert_eq!((outside.creations.len(), outside.sent.len()), (1, 0));
    }
}

// Verifies: LND-152.
#[tokio::test]
async fn the_money_of_the_lender_arrives_before_it_is_paid_out() {
    let world = accepted(|w| {
        w.outside
            .change_terms(|terms| terms.pays_out = lending::modes::PaysOut::Provider);
        w.outside.get().arrived = None;
    })
    .await;
    for not_here in [None, Some(false)] {
        world.outside.get().arrived = not_here;
        tidy(&world).await;
        assert_eq!(state(&world), "disbursing");
        assert_eq!(world.outside.get().sent.len(), 0);
    }
    world.outside.get().arrived = Some(true);
    tidy(&world).await;
    assert_eq!(state(&world), "active");

    // A payout that fails leaves a loan at the lender: a person has to end it.
    let world = accepted(|w| w.outside.get().next = Moved::Ended("refused")).await;
    assert_eq!(state(&world), "cancelled");
    let signals = world.outside.get().signals.clone();
    assert_eq!(signals.len(), 1);
    assert_eq!(signals[0].0, "lending.madeNotPaid");
}

// Verifies: LND-152.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_anywhere_leaves_one_creation_and_one_payout() {
    let ready: Step = |world| {
        Box::pin(async move {
            world.outside.change_terms(|terms| terms.connected = true);
            let mut outside = world.outside.get();
            outside.next = completed(date(2026, 12, 1));
            outside.made = Some(made(&[50_000, 50_000]));
            Ok(())
        })
    };
    let accept: Step = |world: Arc<World>| {
        Box::pin(async move {
            world.keyed(1, "AcceptOffer", acceptance()).await?;
            let done = world.module.tidy(&mut world.context()).await;
            done.map_err(|e| format!("{e:?}"))
        })
    };
    everywhere("creation", "offered", ready, accept, |world| {
        let outside = world.outside.get();
        assert!(outside.creations.len() <= 1);
        format!("{} {}", state(world), outside.sent.len())
    })
    .await;
}

async fn seen(world: &World) -> Result<Value, String> {
    let ask = customer("GetLoan");
    world.call_as(ask, "GetLoan", json!({"loanId": LOAN})).await
}

// Verifies: LND-151.
#[tokio::test]
async fn a_copy_is_renewed_when_old_and_shown_as_old_when_the_lender_is_down() {
    let world = World::staged("a loan").await;
    world.at_lender();
    // No copy and no answer: nothing is shown as true.
    world.outside.get().copy = None;
    assert_eq!(seen(&world).await, Err("WLT-1972".to_owned()));
    let mut newer = Copy {
        state: "overdue".to_owned(),
        principal_left: 70_000,
        interest_due: 500,
        days_late: 4,
        ..copy()
    };
    world.outside.get().copy = Some(newer.clone());
    let shown = seen(&world).await.unwrap();
    assert_eq!(shown["loan"]["outstanding"]["minorUnits"], "70000");
    assert_eq!(shown["loan"]["state"], "LENDING_LOAN_STATE_OVERDUE");
    assert_eq!(shown["asOf"], "2026-12-01T08:59:00.000Z");
    assert!(shown.get("outdated").is_none());
    let asked = world.outside.get().copied;
    // Young enough: the lender is not asked, whatever it would say.
    newer.principal_left = 60_000;
    world.outside.get().copy = Some(newer.clone());
    assert_eq!(seen(&world).await.unwrap(), shown);
    assert_eq!(world.outside.get().copied, asked);
    // Old, and no usable answer: the last copy with its time, marked.
    world.outside.change_terms(|terms| terms.copy_seconds = 0);
    let foreign = Copy {
        currency: "KWD".to_owned(),
        ..newer.clone()
    };
    let more = Copy {
        principal_left: 100_001,
        ..newer.clone()
    };
    let past = Copy {
        as_of: newer.as_of - 1,
        ..newer.clone()
    };
    let unknown = Copy {
        state: "sold".to_owned(),
        ..newer.clone()
    };
    for answer in [None, Some(foreign), Some(more), Some(past), Some(unknown)] {
        world.outside.get().copy = answer.clone();
        let old = seen(&world).await.unwrap();
        assert_eq!(old["outdated"], true, "{answer:?}");
        assert_eq!(old["asOf"], shown["asOf"]);
        assert_eq!(old["loan"], shown["loan"]);
        let listed = world.call_as(customer("ListLoans"), "ListLoans", json!({}));
        let listed = listed.await.unwrap();
        assert_eq!(listed["outdated"], true);
        assert_eq!(listed["entries"][0], shown["loan"]);
    }
    world.outside.get().copy = Some(newer);
    let shown = seen(&world).await.unwrap();
    assert_eq!(shown["loan"]["outstanding"]["minorUnits"], "60000");
}

async fn quote(world: &World, amount: Option<&str>) -> Result<Value, String> {
    let mut request = json!({"loanId": LOAN});
    if let Some(amount) = amount {
        request["amount"] = json!({"currencyCode": "XAF", "minorUnits": amount});
    }
    let ask = customer("PrepareRepayment");
    world.call_as(ask, "PrepareRepayment", request).await
}

// Verifies: LND-069, LND-001.
#[tokio::test]
async fn a_quote_is_that_of_the_lender_and_only_what_it_can_do() {
    let world = World::staged("a loan").await;
    world.at_lender();
    // The first instalment is due today, 20000 of it are paid.
    world.outside.get().today = date(2026, 12, 31);
    let mut there = copy();
    there.instalments[0].paid = 20_000;
    there.instalments[0].penalty = 300;
    (there.principal_left, there.penalty_due) = (81_300, 0);
    there.settlement = Some(82_000);
    world.outside.get().copy = Some(there);
    let whole = quote(&world, None).await.unwrap();
    assert_eq!(whole["total"]["minorUnits"], "82000");
    assert_eq!(whole["principal"]["minorUnits"], "81300");
    assert_eq!(whole["dueNow"]["minorUnits"], "31300");
    let due = quote(&world, Some("31300")).await.unwrap();
    assert_eq!(due["principal"]["minorUnits"], "31300");
    let above = quote(&world, Some("82001")).await;
    assert_eq!(above, Err("WLT-1962".to_owned()));
    // Without the capabilities only what is due can be paid.
    world
        .outside
        .change_terms(|terms| terms.capabilities.clear());
    for refused in [None, Some("31299"), Some("31301")] {
        let done = quote(&world, refused).await;
        assert_eq!(done, Err("WLT-1973".to_owned()), "{refused:?}");
    }
    assert!(quote(&world, Some("31300")).await.is_ok());
    // A copy is never quoted.
    world.outside.get().copy = None;
    let down = quote(&world, Some("31300")).await;
    assert_eq!(down, Err("WLT-1972".to_owned()));
}
