// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A stop at every boundary of the flows without a request of their own and of the newer
//! operations, then the repeat: one effect, nothing half done.

use core::future::Future;
use core::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::AtomicU32;

use jiff::civil::date;
use kit_contract::shared::closure::{CloseRequest, ClosureParticipant, op};
use kit_contract::{Approval, Caller, Wire, testing};
use kit_flow::Boundaries;
use kit_ids::{LoanId, MovementId, PartyId};
use kit_money::Money;
use lending::ports::{Accepted, Paid, Received};
use serde_json::json;

use crate::fakes::{PERSON, WALLET, completed, xaf};
use crate::staff_stops::everywhere as staff_everywhere;
use crate::stops::StopAt;
use crate::world::{World, app, customer};

const LOAN: &str = "lon_01m8qedc00e008000000000001";
const MOVEMENT: &str = "mov_01m8qedc00e008000000000009";

type Run = Pin<Box<dyn Future<Output = Result<(), String>> + Send>>;
type Step = fn(Arc<World>) -> Run;

/// Stops `run` at each boundary in turn and repeats it: it ends as after one whole run.
async fn everywhere(
    name: &str,
    given: &str,
    prepare: Step,
    run: Step,
    shape: fn(&World) -> String,
) {
    let mut whole = None;
    for nth in 0..60_u32 {
        let world = Arc::new(World::staged(given).await);
        prepare(Arc::clone(&world)).await.unwrap();
        if nth == 0 {
            run(Arc::clone(&world)).await.unwrap();
            world.module.tidy(&mut world.context()).await.unwrap();
            whole = Some(shape(&world));
            continue;
        }
        let mut watched = world.module.clone();
        watched.watched_by(Boundaries::watched(Arc::new(StopAt(AtomicU32::new(nth)))));
        let stopped = Arc::new(World::with(&world, watched));
        let mut first = tokio::task::JoinSet::new();
        first.spawn(run(stopped));
        let done = first.join_next().await.unwrap();
        let repeat = run(Arc::clone(&world)).await;
        assert!(repeat.is_ok(), "{name} after stop {nth}: {repeat:?}");
        world.module.tidy(&mut world.context()).await.unwrap();
        assert_eq!(Some(shape(&world)), whole, "{name}, stop {nth}");
        if done.is_ok() {
            assert!(nth > 1, "{name} has no boundary");
            return;
        }
    }
    panic!("{name} never ran through");
}

fn ready(_: Arc<World>) -> Run {
    Box::pin(async { Ok(()) })
}

fn tidying(world: Arc<World>) -> Run {
    Box::pin(async move {
        let done = world.module.tidy(&mut world.context()).await;
        done.map_err(|e| format!("{e:?}"))
    })
}

/// A payment that `movement` holds under its ID.
fn holds(world: &World, amount: i64) {
    let movement = MovementId::parse(MOVEMENT).unwrap();
    let paid = Received {
        loan: LoanId::parse(LOAN).unwrap(),
        amount: Money::new(xaf(), amount),
        authorised_on: date(2026, 12, 1),
        source: WALLET.to_owned(),
        kind: Paid::Repayment,
    };
    let mut outside = world.outside.get();
    outside.repayments.insert(movement, paid.clone());
    outside.waiting.insert(movement, paid);
}

fn repaying(world: Arc<World>) -> Run {
    Box::pin(async move {
        let movement = MovementId::parse(MOVEMENT).unwrap();
        let mut context = world.context();
        let done = world.module.follow_repayment(&mut context, movement).await;
        done.map_err(|e| format!("{e:?}"))
    })
}

fn balances(world: &World) -> String {
    let sent = world
        .outside
        .get()
        .sent
        .iter()
        .map(|p| p.key.clone())
        .collect::<std::collections::BTreeSet<_>>();
    let stored = world.db.ask(
        "SELECT (SELECT state || outstanding || jsonb_array_length(schedule) FROM lending.loan) \
         || ' ' || (SELECT count(*) FROM lending.allocation) || ' ' \
         || (SELECT count(*) FROM lending.reschedule)",
    );
    format!("{stored} {}", sent.len())
}

// Verifies: LND-070, LND-072.
#[tokio::test(flavor = "multi_thread")]
async fn stops_of_a_shorter_term_and_of_the_return_of_an_excess() {
    let part: Step = |world| {
        Box::pin(async move {
            holds(&world, 60_000);
            Ok(())
        })
    };
    everywhere("shorter term", "a loan", part, repaying, balances).await;
    let more: Step = |world| {
        Box::pin(async move {
            holds(&world, 200_000);
            Ok(())
        })
    };
    let both: Step = |world| {
        Box::pin(async move {
            repaying(Arc::clone(&world)).await?;
            tidying(world).await
        })
    };
    everywhere("excess", "a loan", more, both, balances).await;
}

// Verifies: LND-069, LND-102, LND-073.
#[tokio::test(flavor = "multi_thread")]
async fn stops_of_a_reserved_repayment_a_batch_and_a_lapsed_notice() {
    let connected: Step = |world| {
        Box::pin(async move {
            holds(&world, 1_000);
            world.outside.change_terms(|t| t.connected = true);
            let mut outside = world.outside.get();
            outside.lender_has = Some(Accepted::Absent);
            outside.lender_says = Some(Accepted::Yes);
            Ok(())
        })
    };
    let reserved: Step = |world| {
        Box::pin(async move {
            let movement = MovementId::parse(MOVEMENT).unwrap();
            let mut context = world.context();
            let done = world.module.follow_reserved(&mut context, movement).await;
            done.map_err(|e| format!("{e:?}"))
        })
    };
    everywhere("follow_reserved", "a loan", connected, reserved, |world| {
        let stored = world
            .db
            .ask("SELECT string_agg(state || reported::text, ',') FROM lending.provider_repayment");
        format!("{stored} {}", world.outside.get().lender_got.len())
    })
    .await;
    let paid: Step = |world| {
        Box::pin(async move {
            let advance = crate::covering::advance().await;
            let terms = advance.outside.get().terms.clone();
            let schedule = "UPDATE lending.loan SET auto_state = 'on', auto_source = \
                 'wal_01m8qedc00e008000000000001', mandate_ref = 'mandate-1'";
            world.by_the_owner(schedule);
            holds(&world, 600);
            let merchant = PartyId::parse(PERSON).unwrap();
            let mut outside = world.outside.get();
            outside.terms = terms;
            let batch = (merchant, Money::new(xaf(), 4_000));
            outside.batches.insert("batch-1".to_owned(), batch);
            outside.next = completed(date(2026, 12, 1));
            let movement = MovementId::parse("mov_01m8qedc00e008000000000001").unwrap();
            let found = outside.repayments[&MovementId::parse(MOVEMENT).unwrap()].clone();
            outside.repayments.insert(movement, found);
            Ok(())
        })
    };
    let batch: Step = |world| {
        Box::pin(async move {
            let mut context = world.context();
            let done = world.module.follow_batch(&mut context, "batch-1").await;
            done.map_err(|e| format!("{e:?}"))
        })
    };
    everywhere("follow_batch", "a loan", paid, batch, |world| {
        let stored = world
            .db
            .ask("SELECT string_agg(state || amount, ',') FROM lending.batch_debit");
        format!("{stored} {}", balances(world))
    })
    .await;
    let noticed: Step = |world| {
        Box::pin(async move {
            world.outside.get().today = date(2026, 12, 11);
            world.call("CancelLoan", json!({"loanId": LOAN})).await?;
            world.outside.get().today = date(2027, 1, 11);
            Ok(())
        })
    };
    everywhere("lapse_notices", "a loan", noticed, tidying, |world| {
        let told = world
            .outside
            .get()
            .reminders
            .iter()
            .map(|r| r.0.clone())
            .collect::<std::collections::BTreeSet<_>>();
        let stored = world.db.ask("SELECT state FROM lending.cancellation");
        format!("{stored} {}", told.len())
    })
    .await;
}

// Verifies: LND-060, LND-090, LND-092, LND-110.
#[tokio::test(flavor = "multi_thread")]
async fn stops_of_a_decision_a_permission_and_both_steps_of_help() {
    let auto: Step = |world| {
        Box::pin(async move {
            let request = json!({"loanId": LOAN, "enabled": true, "partialAllowed": true,
                "sourceRef": WALLET});
            world.keyed(1, "SetAutoRepayment", request).await.map(drop)
        })
    };
    everywhere("SetAutoRepayment", "a loan", ready, auto, |world| {
        // Not the version: a repeat may write the same permission once more.
        let stored = world.db.ask(
            "SELECT auto_state || auto_partial::text || auto_source || mandate_ref \
             FROM lending.loan",
        );
        let keys = world.outside.get().mandates.clone();
        let keys: std::collections::BTreeSet<_> = keys.into_iter().collect();
        format!("{stored} {}", keys.len())
    })
    .await;
    let decided = "SELECT (SELECT count(*) FROM lending.request)::text || ' ' || (SELECT state \
         FROM lending.application WHERE id = 'app_01m8qedc00e008000000000001') || ' ' \
         || (SELECT count(*) FROM lending.offer)";
    let approve = || {
        json!({"applicationId": app(1), "choice": "LENDING_DECISION_CHOICE_APPROVE",
            "amount": {"currencyCode": "XAF", "minorUnits": "100000"}, "term": 6,
            "reasonCode": "checked"})
    };
    staff_everywhere("DecideApplication", "in review", decided, approve).await;
    let help = "SELECT (SELECT count(*) FROM lending.request)::text || ' ' \
         || (SELECT state || coalesce(approved_by, '') FROM lending.hardship)";
    staff_everywhere("DecideHardship", "a request is open", help, || {
        json!({"loanId": LOAN, "hardshipId": "01920000-0000-7000-8000-000000000001",
            "step": "LENDING_HARDSHIP_STEP_PROPOSE", "optionCode": "longer_term", "term": 8,
            "reasonCode": "checked"})
    })
    .await;
    staff_everywhere("DecideHardship", "an option proposed", help, || {
        json!({"loanId": LOAN, "hardshipId": "01920000-0000-7000-8000-000000000001",
            "step": "LENDING_HARDSHIP_STEP_APPROVE", "optionCode": "longer_term", "term": 8,
            "reasonCode": "checked"})
    })
    .await;
}

fn guarantees(world: &World) -> String {
    world.db.ask(
        "SELECT (SELECT coalesce(string_agg(state || informed::text, ','), '') \
         FROM lending.guarantee) || ' ' || (SELECT count(*) FROM lending.guarantee_view) || ' ' \
         || (SELECT string_agg(state, ',' ORDER BY id) FROM lending.application)",
    )
}

fn answering(world: Arc<World>, key: u32, accept: bool) -> Run {
    Box::pin(async move {
        let mut request = json!({"code": "invite-1", "accept": accept});
        if accept {
            request["versionHash"] = json!("0".repeat(64));
        }
        let ask = customer("AnswerGuarantee").showing(&[Approval::Approve]);
        let done = world.keyed_as(key, ask, "AnswerGuarantee", request).await;
        done.map(drop)
    })
}

// Verifies: LND-104, LND-105.
#[tokio::test(flavor = "multi_thread")]
async fn stops_of_the_flows_of_a_guarantor() {
    let preview: Step = |world| {
        Box::pin(async move {
            let request = json!({"applicationId": app(1)});
            world.keyed(1, "GetGuarantee", request).await.map(drop)
        })
    };
    let offered: Step = |world| {
        Box::pin(async move {
            world.outside.change_terms(|t| {
                t.products[0].guarantor = lending::product::GuarantorNeed::Required;
            });
            world.offered(1, "true");
            Ok(())
        })
    };
    everywhere("preview", "", offered, preview, guarantees).await;
    let invited: Step = |world| {
        Box::pin(async move {
            world.invited("invite-1");
            Ok(())
        })
    };
    let look: Step = |world| {
        Box::pin(async move {
            let request = json!({"code": "invite-1"});
            world.keyed(2, "GetGuarantee", request).await.map(drop)
        })
    };
    everywhere("GetGuarantee", "", invited, look, guarantees).await;
    let yes: Step = |world| answering(world, 3, true);
    everywhere("accept", "", invited, yes, guarantees).await;
    let accepted: Step = |world| {
        Box::pin(async move {
            world.invited("invite-1");
            answering(world, 3, true).await
        })
    };
    let back: Step = |world| answering(world, 4, false);
    everywhere("withdraw", "", accepted, back, guarantees).await;
}

// Verifies: LND-130, LND-140, LND-150, LND-105.
#[tokio::test(flavor = "multi_thread")]
async fn stops_of_the_upkeep_of_records_sheets_and_notices_and_of_closing() {
    let due: Step = |world| {
        Box::pin(async move {
            world.invited("invite-1");
            answering(Arc::clone(&world), 3, true).await?;
            world.by_the_owner(
                "UPDATE lending.loan SET disbursed_on = '2026-11-15', state = 'overdue'",
            );
            world.by_the_owner(
                "INSERT INTO lending.guarantee_notice SELECT uuidv7(), g.id, \
                 'lon_01m8qedc00e008000000000001', 'overdue', false, gen_random_uuid() \
                 FROM lending.guarantee AS g",
            );
            world.by_the_owner(
                "INSERT INTO lending.sheet SELECT application_id, version, \
                 (SELECT borrower FROM lending.loan), 'sheet-1', false, gen_random_uuid() \
                 FROM lending.offer LIMIT 1",
            );
            Ok(())
        })
    };
    everywhere("upkeep", "a loan", due, tidying, |world| {
        let stored = world.db.ask(
            "SELECT (SELECT string_agg(state || number, ',') FROM lending.bureau_record) || ' ' \
             || (SELECT bool_and(sent)::text FROM lending.sheet) || ' ' \
             || (SELECT bool_and(sent)::text FROM lending.guarantee_notice) || ' ' \
             || (SELECT count(*) FROM lending.kit_outbox \
                 WHERE kind = 'lending.guarantorNotice.v1')",
        );
        let records = world.outside.get().records.clone();
        let records: std::collections::BTreeSet<_> = records.into_iter().collect();
        format!("{stored} {}", records.len())
    })
    .await;
    let close: Step = |world| {
        Box::pin(async move {
            let request = json!({"partyId": PERSON,
                "closureId": "cas_01m8qedc00e008000000000001"});
            let request = CloseRequest::accept(request).map_err(|e| format!("{e:?}"))?;
            let admitted = testing::admitted::<op::Close>(Caller::System).unwrap();
            let mut context = world.context();
            let done = world.module.close(&mut context, &admitted, request).await;
            done.map(drop).map_err(|e| format!("{e:?}"))
        })
    };
    everywhere("Close", "", ready, close, |world| world.column(1, "state")).await;
}
