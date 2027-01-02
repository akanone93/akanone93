// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Automatic payment: one payment per bill, the limit, retries, skips, stops, and the rules of
//! the database.

use kit_contract::{Caller, Wire};
use payments::{
    BillFound, CancelAutoPayRequest, MovementNews, PauseAutoPayRequest, PaymentApi,
    PrepareBillRequest, RemoveBillerRequest, ResumeAutoPayRequest, RunRefusal, RunSent,
    SaveBillerRequest, SetAutoPayRequest, SkipAutoPayRequest, op,
};
use serde_json::json;

use crate::bills::{bill, check, set_bill, world};
use crate::stubs::money;
use crate::world::World;

const WALLET: &str = "wal_01m8qedc00e008000000000001";
pub(crate) const ACCOUNT: &str = "12345678";

async fn save(world: &World, biller: &str, account: &str) -> String {
    let mut ctx = world.context();
    let admitted = world.call::<op::SaveBiller>(Caller::Customer);
    let value = json!({"billerId": biller, "values": [{"key": "account", "value": account}],
        "reminders": false});
    let request = SaveBillerRequest::accept(value).unwrap();
    let answer = world.module.save_biller(&mut ctx, &admitted, request).await;
    answer.unwrap().saved.saved_id.to_string()
}

pub(crate) async fn set(
    world: &World,
    approval: u32,
    saved: &str,
    limit: i64,
) -> Result<String, String> {
    let mut ctx = world.context();
    let admitted = world.approved::<op::SetAutoPay>(approval, "mandate");
    let value = json!({"savedId": saved, "source": {"walletId": WALLET},
        "amountLimit": money(limit).write()});
    let request = SetAutoPayRequest::accept(value).unwrap();
    let answer = world
        .module
        .set_auto_pay(&mut ctx, &admitted, request)
        .await;
    answer
        .map(|a| a.auto_pay.write().to_string())
        .map_err(|e| format!("{e:?}"))
}

/// A world with a saved biller, a bill of 500 due on 2026-12-04 and a limit of 1,000.
pub(crate) async fn set_up() -> (World, String, String) {
    let (world, biller) = world().await;
    let saved = save(&world, &biller, ACCOUNT).await;
    set_bill(
        &world,
        ACCOUNT,
        BillFound::Due(bill(ACCOUNT, Some("a"), 500)),
    );
    set(&world, 1, &saved, 1_000).await.unwrap();
    (world, biller, saved)
}

pub(crate) fn at(world: &World, day: &str, minute: u32) {
    let mut rules = world.stub.rules.lock().unwrap();
    day.clone_into(&mut rules.today);
    rules.minute_of_day = minute;
}

pub(crate) async fn notice(world: &World) {
    let mut ctx = world.context();
    world.module.notice_bills(&mut ctx, 10).await.unwrap();
}

pub(crate) async fn run(world: &World) {
    let mut ctx = world.context();
    world.module.run_auto_pays(&mut ctx, 10).await.unwrap();
}

/// State and reason of the only run.
pub(crate) fn run_state(world: &World) -> String {
    let asked = "SELECT string_agg(concat_ws(' ', state, reason, attempt), ';' ORDER BY number) \
                 FROM payment.auto_run";
    world.db.ask(asked)
}

pub(crate) fn auto_state(world: &World) -> String {
    world
        .db
        .ask("SELECT concat_ws(' ', state, failures) FROM payment.auto_pay")
}

pub(crate) fn events(world: &World, name: &str) -> String {
    let strange = world.db.ask(
        "SELECT count(*) FROM payment.kit_outbox AS o JOIN payment.saved_biller AS s \
         ON s.id = o.data::jsonb->>'savedBillerId' \
         WHERE o.data::jsonb->>'partyId' IS DISTINCT FROM s.party_id",
    );
    assert_eq!(strange, "0", "an event without the customer of its biller");
    let asked = format!(
        "SELECT count(*) FROM payment.kit_outbox WHERE position('{name}' in kit_outbox::text) > 0"
    );
    world.db.ask(&asked)
}

pub(crate) fn sends(world: &World) -> usize {
    world.stub.set(|s| s.sends.len())
}

/// Movement says this about every sending so far.
pub(crate) fn movement_says(world: &World, news: MovementNews) {
    world.stub.set(|s| {
        for standing in s.standing.values_mut() {
            if let Some((_, known)) = standing.movement.as_mut() {
                *known = news;
            }
        }
    });
}

/// The quotes of the runs end and movement says that none can follow.
pub(crate) fn quotes_end(world: &World) {
    world.age(
        "payment.purchase",
        "UPDATE payment.purchase SET quote_expires_at = now() - interval '1 minute' \
         WHERE state = 'prepared'",
    );
}

async fn skip(world: &World) -> Result<String, String> {
    let id = world.db.ask("SELECT id FROM payment.auto_run");
    let admitted = world.call::<op::SkipAutoPay>(Caller::Customer);
    let request = SkipAutoPayRequest::accept(json!({"runId": id})).unwrap();
    let mut ctx = world.context();
    let cause = kit_db::Cause::operation("payment.SkipAutoPay");
    let answer = ctx
        .transaction_boxed(cause, |tx| {
            let (admitted, request) = (&admitted, request.clone());
            Box::pin(async move {
                let done = world.module.skip_auto_pay(tx, admitted, request).await;
                Ok::<_, kit_db::DbError>(
                    done.map(|a| a.state.write().to_string())
                        .map_err(|e| format!("{e:?}")),
                )
            })
        })
        .await;
    answer.unwrap()
}

/// Pauses or resumes; false where it is refused.
async fn turn(world: &World, saved: &str, pause: bool) -> bool {
    let mut ctx = world.context();
    let cause = kit_db::Cause::operation("payment.PauseAutoPay");
    let value = json!({"savedId": saved});
    let done = ctx
        .transaction_boxed(cause, |tx| {
            let value = value.clone();
            Box::pin(async move {
                let done = if pause {
                    let admitted = world.call::<op::PauseAutoPay>(Caller::Customer);
                    let request = PauseAutoPayRequest::accept(value).unwrap();
                    let answer = world.module.pause_auto_pay(tx, &admitted, request).await;
                    answer.is_ok()
                } else {
                    let admitted = world.call::<op::ResumeAutoPay>(Caller::Customer);
                    let request = ResumeAutoPayRequest::accept(value).unwrap();
                    let answer = world.module.resume_auto_pay(tx, &admitted, request).await;
                    answer.is_ok()
                };
                Ok::<_, kit_db::DbError>(done)
            })
        })
        .await;
    done.unwrap()
}

// Verifies: PMT-042 (S).
#[tokio::test]
async fn a_set_up_needs_its_own_approval_and_a_biller_that_reads_bills() {
    let (world, biller, saved) = set_up().await;
    let second = save(&world, &biller, "87654321").await;
    // An approval counts once, also for more of the same.
    let again = set(&world, 1, &second, 1_000).await.unwrap_err();
    assert!(again.contains("AUTOPAY_APPROVAL_NEEDED"), "{again}");
    let raised = set(&world, 1, &saved, 5_000).await.unwrap_err();
    assert!(raised.contains("AUTOPAY_APPROVAL_NEEDED"), "{raised}");
    set(&world, 2, &saved, 5_000).await.unwrap();
    let mut ctx = world.context();
    world.module.end_mandates(&mut ctx, 10).await.unwrap();
    assert_eq!(
        world.stub.set(|s| s.ended.clone()),
        ["mnd_01m8qedc00e008000000000001"]
    );
    let stored = "SELECT concat_ws(' ', amount_limit, mandate_id, state) FROM payment.auto_pay";
    assert_eq!(
        world.db.ask(stored),
        "5000 mnd_01m8qedc00e008000000000002 active"
    );
    world.age(
        "payment.biller",
        r#"UPDATE payment.biller SET reads_bill = false,
         details = regexp_replace(details, '"readsBill": *true', '"readsBill":false')"#,
    );
    let refused = set(&world, 3, &second, 1_000).await.unwrap_err();
    assert!(refused.contains("AUTOPAY_NOT_POSSIBLE"), "{refused}");
}

// Verifies: PMT-043, PMT-045.
// Example: PMT-043/a (F).
#[tokio::test]
async fn a_bill_is_announced_and_paid_once_on_its_day() {
    let (world, _, _) = set_up().await;
    at(&world, "2026-12-01", 600);
    notice(&world).await;
    assert_eq!(run_state(&world), "");
    at(&world, "2026-12-02", 600);
    notice(&world).await;
    notice(&world).await;
    assert_eq!(run_state(&world), "noticed 0");
    assert_eq!(events(&world, "autoPayUpcoming"), "1");
    run(&world).await;
    at(&world, "2026-12-04", 359);
    run(&world).await;
    assert_eq!(sends(&world), 0, "before the day and the time");
    at(&world, "2026-12-04", 360);
    tokio::join!(run(&world), run(&world));
    run(&world).await;
    assert_eq!(sends(&world), 1);
    assert_eq!(run_state(&world), "submitted 1");
    // PMT-047: while it is pending, nothing else is tried, also after its quote.
    at(&world, "2026-12-09", 1_200);
    run(&world).await;
    assert_eq!(sends(&world), 1);
    let late = skip(&world).await.unwrap_err();
    assert!(late.contains("RUN_ALREADY_SENT"), "{late}");
    movement_says(&world, MovementNews::Completed);
    run(&world).await;
    assert_eq!(run_state(&world), "paid paid 1");
    assert_eq!(auto_state(&world), "active 0");
    // The biller still shows the paid bill: it is not paid again.
    world.age(
        "payment.auto_pay",
        "UPDATE payment.auto_pay SET looked_on = NULL",
    );
    notice(&world).await;
    run(&world).await;
    assert_eq!(sends(&world), 1);
}

// Verifies: PMT-043, PMT-044.
// Example: PMT-044/a (I).
#[tokio::test]
async fn a_skipped_paid_or_too_large_bill_is_not_paid() {
    let (world, _, _) = set_up().await;
    at(&world, "2026-12-02", 600);
    notice(&world).await;
    skip(&world).await.unwrap();
    at(&world, "2026-12-04", 600);
    run(&world).await;
    assert_eq!(sends(&world), 0);
    assert_eq!(run_state(&world), "skipped skipped 0");
    // The next bill is one above the limit: nothing is paid and it is told.
    let large = bill(ACCOUNT, Some("b"), 1_001);
    set_bill(&world, ACCOUNT, BillFound::Due(large));
    world.age(
        "payment.auto_pay",
        "UPDATE payment.auto_pay SET looked_on = NULL",
    );
    notice(&world).await;
    assert_eq!(run_state(&world), "skipped skipped 0;failed above_limit 0");
    assert_eq!(events(&world, "autoPayFailed"), "1");
    // A bill that grew is announced again; one that grew over the limit fails.
    for (number, grown, expected) in [
        ("c", 900, "noticed 0"),
        ("d", 1_001, "failed above_limit 0"),
    ] {
        let small = bill(ACCOUNT, Some(number), 400);
        set_bill(&world, ACCOUNT, BillFound::Due(small));
        world.age(
            "payment.auto_pay",
            "UPDATE payment.auto_pay SET looked_on = NULL",
        );
        at(&world, "2026-12-02", 600);
        notice(&world).await;
        let more = bill(ACCOUNT, Some(number), grown);
        set_bill(&world, ACCOUNT, BillFound::Due(more));
        at(&world, "2026-12-04", 600);
        run(&world).await;
        let last = run_state(&world);
        assert!(last.ends_with(expected), "{last}");
    }
    assert_eq!(sends(&world), 0);
    let announced = bill(ACCOUNT, Some("c"), 900);
    set_bill(&world, ACCOUNT, BillFound::Due(announced));
    at(&world, "2026-12-06", 600);
    run(&world).await;
    assert_eq!(sends(&world), 1, "on the new date");
}

// Verifies: PMT-046.
// Example: PMT-046/a (F).
#[tokio::test]
async fn missing_funds_are_tried_at_each_time_and_then_fail() {
    let (world, _, saved) = set_up().await;
    at(&world, "2026-12-02", 600);
    notice(&world).await;
    world.stub.set(|s| s.sending = Some(RunSent::Unfunded));
    for (attempt, minute) in [(1, 360), (2, 720), (3, 1_080)] {
        at(&world, "2026-12-04", minute - 1);
        run(&world).await;
        assert_eq!(sends(&world), attempt - 1);
        at(&world, "2026-12-04", minute);
        run(&world).await;
        run(&world).await;
        assert_eq!(sends(&world), attempt);
        assert_eq!(run_state(&world), format!("submitted {attempt}"));
        quotes_end(&world);
        run(&world).await;
    }
    assert_eq!(run_state(&world), "failed no_funds 3");
    assert_eq!(events(&world, "autoPayFailed"), "1");
    assert_eq!(auto_state(&world), "active 1");
    // Two more failed runs in a row pause the set-up.
    world.stub.set(|s| s.no_quote = Some(RunRefusal::Refused));
    for number in ["b", "c"] {
        set_bill(
            &world,
            ACCOUNT,
            BillFound::Due(bill(ACCOUNT, Some(number), 500)),
        );
        world.age(
            "payment.auto_pay",
            "UPDATE payment.auto_pay SET looked_on = NULL",
        );
        at(&world, "2026-12-04", 600);
        notice(&world).await;
        at(&world, "2026-12-06", 600);
        run(&world).await;
    }
    assert_eq!(auto_state(&world), "paused 3");
    assert!(turn(&world, &saved, false).await);
    assert_eq!(auto_state(&world), "active 0");
}

// Verifies: PMT-045.
// Example: PMT-045/a (F).
#[tokio::test]
async fn a_manual_payment_and_an_unanswered_sending_give_one_payment() {
    let (world, biller, _) = set_up().await;
    at(&world, "2026-12-02", 600);
    notice(&world).await;
    // The customer prepares the same bill by hand.
    let lookup = check(&world, &biller, ACCOUNT)
        .await
        .unwrap()
        .bill
        .lookup_id;
    let admitted = world.call::<op::PrepareBill>(Caller::Customer);
    let value = json!({"lookupId": lookup.as_str(), "source": {"walletId": WALLET}});
    let request = PrepareBillRequest::accept(value).unwrap();
    let mut ctx = world.context();
    world
        .module
        .prepare_bill(&mut ctx, &admitted, request.clone())
        .await
        .unwrap();
    at(&world, "2026-12-04", 600);
    run(&world).await;
    assert_eq!(sends(&world), 0, "the bill is in payment");
    quotes_end(&world);
    let mut ctx = world.context();
    world.module.settle_purchases(&mut ctx, 10).await.unwrap();
    // The answer to the sending is lost, and then it is taken: the same key both times.
    world.stub.set(|s| s.sending = Some(RunSent::Unknown));
    run(&world).await;
    run(&world).await;
    world.stub.set(|s| s.sending = None);
    run(&world).await;
    run(&world).await;
    let keys = world.stub.set(|s| s.sends.clone());
    assert_eq!(keys.len(), 3);
    assert!(keys.iter().all(|sent| *sent == keys[0]), "{keys:?}");
    // By hand now it is refused.
    let admitted = world.call::<op::PrepareBill>(Caller::Customer);
    let fresh = check(&world, &biller, ACCOUNT)
        .await
        .unwrap()
        .bill
        .lookup_id;
    let value = json!({"lookupId": fresh.as_str(), "source": {"walletId": WALLET}});
    let request = PrepareBillRequest::accept(value).unwrap();
    let mut ctx = world.context();
    let answer = world
        .module
        .prepare_bill(&mut ctx, &admitted, request)
        .await;
    let refused = format!("{:?}", answer.map(|_| ()));
    assert!(refused.contains("ALREADY_BEING_PAID"), "{refused}");
    // The database holds a pending run as it is (PMT-047).
    let back = "UPDATE payment.auto_run SET state = 'noticed', answer = 'unfunded'";
    assert!(world.by_hand(back).is_err());
    let paid = "UPDATE payment.auto_run SET state = 'paid'";
    assert!(world.by_hand(paid).is_err());
}

// Verifies: PMT-048, PMT-049 (I).
#[tokio::test]
async fn pause_stop_cancel_and_closing_end_the_payments() {
    let (world, biller, saved) = set_up().await;
    at(&world, "2026-12-02", 600);
    notice(&world).await;
    let party = world.db.ask("SELECT party_id FROM payment.auto_pay");
    let id = kit_ids::PartyId::parse(&party).unwrap();
    let mut ctx = world.context();
    let stopped = world.module.party_status_changed(&mut ctx, id, false);
    stopped.await.unwrap();
    assert_eq!(auto_state(&world), "paused 0");
    assert!(
        !turn(&world, &saved, false).await,
        "not while it is stopped"
    );
    let resumed = "UPDATE payment.auto_pay SET state = 'active'";
    assert!(world.by_hand(resumed).is_err());
    at(&world, "2026-12-04", 600);
    run(&world).await;
    assert_eq!(
        (sends(&world), run_state(&world).as_str()),
        (0, "failed paused 0")
    );
    let back = world.module.party_status_changed(&mut ctx, id, true);
    back.await.unwrap();
    assert!(turn(&world, &saved, false).await);
    // A stopped biller pays nothing and pauses.
    set_bill(
        &world,
        ACCOUNT,
        BillFound::Due(bill(ACCOUNT, Some("b"), 500)),
    );
    at(&world, "2026-12-03", 600);
    notice(&world).await;
    world.age(
        "payment.biller",
        "UPDATE payment.biller SET state = 'stopped'",
    );
    at(&world, "2026-12-05", 600);
    run(&world).await;
    assert_eq!(
        (sends(&world), auto_state(&world).as_str()),
        (0, "paused 1")
    );
    assert!(!turn(&world, &saved, false).await, "stopped biller");
    let admitted = world.call::<op::CancelAutoPay>(Caller::Customer);
    let request = CancelAutoPayRequest::accept(json!({"savedId": saved})).unwrap();
    let cancel = world.module.cancel_auto_pay(&mut ctx, &admitted, request);
    cancel.await.unwrap();
    assert_eq!(world.stub.set(|s| s.ended.len()), 1);
    assert!(!turn(&world, &saved, false).await, "cancelled is final");
    let revived = "UPDATE payment.auto_pay SET state = 'active'";
    assert!(world.by_hand(revived).is_err());

    // Removing the saved biller and closing the party end the next set-up.
    world.age(
        "payment.biller",
        "UPDATE payment.biller SET state = 'active'",
    );
    set(&world, 4, &saved, 1_000).await.unwrap();
    let limit = "UPDATE payment.auto_pay SET amount_limit = 9000 WHERE state = 'active'";
    assert!(world.by_hand(limit).is_err(), "no new approval");
    let second = save(&world, &biller, "87654321").await;
    set(&world, 5, &second, 1_000).await.unwrap();
    let admitted = world.call::<op::RemoveBiller>(Caller::Customer);
    let request = RemoveBillerRequest::accept(json!({"savedId": saved})).unwrap();
    let cause = kit_db::Cause::operation("payment.RemoveBiller");
    ctx.transaction_boxed(cause, |tx| {
        let (admitted, request) = (&admitted, request.clone());
        let module = &world.module;
        Box::pin(async move {
            module.remove_biller(tx, admitted, request).await.unwrap();
            Ok::<_, kit_db::DbError>(())
        })
    })
    .await
    .unwrap();
    let running = "SELECT count(*) FROM payment.auto_pay WHERE state <> 'cancelled'";
    assert_eq!(world.db.ask(running), "1");
    assert_eq!(world.module.obligations(&mut ctx, id).await.unwrap(), []);
    world.module.close_party(&mut ctx, id).await.unwrap();
    assert_eq!(world.db.ask(running), "0");
    assert_eq!(world.stub.set(|s| s.ended.len()), 3);
    let left = "SELECT count(*) FROM payment.saved_biller WHERE NOT removed";
    assert_eq!(world.db.ask(left), "0");
}

// Verifies: PMT-045 (F).
#[tokio::test]
async fn two_jobs_at_once_pay_one_bill_once() {
    let (world, _, _) = set_up().await;
    at(&world, "2026-12-02", 600);
    notice(&world).await;
    at(&world, "2026-12-04", 600);
    let (mut one, mut other) = (world.context(), world.context());
    let _ = tokio::join!(
        world.module.run_auto_pays(&mut one, 100),
        world.module.run_auto_pays(&mut other, 100),
    );
    run(&world).await;
    assert_eq!(sends(&world), 1);
}

// Verifies: TRS-020.
#[tokio::test]
async fn a_stop_counts_no_failure_and_the_next_bill_is_paid_once() {
    let (world, _, _) = set_up().await;
    world.stub.set(|s| s.no_quote = Some(RunRefusal::Stopped));
    for number in ["a", "b", "c", "d", "e"] {
        let next = bill(ACCOUNT, Some(number), 500);
        set_bill(&world, ACCOUNT, BillFound::Due(next));
        world.age(
            "payment.auto_pay",
            "UPDATE payment.auto_pay SET looked_on = NULL",
        );
        at(&world, "2026-12-02", 600);
        notice(&world).await;
        at(&world, "2026-12-04", 600);
        run(&world).await;
    }
    assert_eq!(auto_state(&world), "active 0");
    assert_eq!(events(&world, "autoPayFailed"), "5");

    // The stop reaches the sending too.
    world.stub.set(|s| {
        s.no_quote = None;
        s.sending = Some(RunSent::Stopped);
    });
    let pay = async |number: &str| {
        let next = bill(ACCOUNT, Some(number), 500);
        set_bill(&world, ACCOUNT, BillFound::Due(next));
        world.age(
            "payment.auto_pay",
            "UPDATE payment.auto_pay SET looked_on = NULL",
        );
        at(&world, "2026-12-02", 600);
        notice(&world).await;
        at(&world, "2026-12-04", 600);
        run(&world).await;
        quotes_end(&world);
        run(&world).await;
    };
    pay("f").await;
    assert_eq!(auto_state(&world), "active 0");
    assert_eq!(events(&world, "autoPayFailed"), "6");

    world.stub.set(|s| s.sending = None);
    let before = sends(&world);
    pay("g").await;
    assert_eq!(sends(&world), before + 1);
}
