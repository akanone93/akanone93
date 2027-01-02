// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One rule for each test: what the database holds after it, what an outage leaves, and what a
//! part that answers wrongly can reach.

use std::sync::atomic::Ordering;

use kit_contract::{Caller, Wire};
use payments::{
    BillFound, BillerPayment, DebitNews, Holder, IssuedToken, MovementNews, PaymentError,
    PaymentTokenState, PrepareBillRequest, Resolved, RunSent, Standing, op,
};
use serde_json::json;

use crate::bills::{bill, check, reference, refused, set_bill};
use crate::debits::{announce, confirm, list, reclaim, said, states};
use crate::paying::{end_quotes, looked, looked_by_another, prepare, seen, state, told, wanted};
use crate::tokens::{MOVEMENT, TOKEN, again, collect, events, gives, paid, read, resend};
use crate::world::World;
use crate::{airtime, auto, debits, paying, saved, shops};

const WALLET: &str = "wal_01m8qedc00e008000000000001";
const ACCOUNT: &str = "12345678";
const COUNT: &str = "SELECT count(*) FROM payment.purchase";

// Verifies: PMT-006.
// Example: PMT-006/a (F).
#[tokio::test]
async fn five_failures_of_twenty_mark_the_biller_once() {
    let (world, id) = crate::bills::world().await;
    let mut ctx = world.context();
    let state = "SELECT state FROM payment.biller";
    for n in 1..=20 {
        // Before the sample is large enough nothing is said, however bad it looks.
        world.module.measure_billers(&mut ctx).await.unwrap();
        assert_eq!(world.db.ask(state), "active", "{n}");
        world.stub.rules.lock().unwrap().lookups_per_hour = 300;
        let lookup = looked(&world, &id, &format!("100000{n:02}"), 500).await;
        let prepared = prepare(&world, &lookup).await.unwrap();
        let news = if n <= 5 {
            MovementNews::Failed
        } else {
            MovementNews::Completed
        };
        told(&world, seen(&prepared, n, 500, news)).await;
    }
    world.module.measure_billers(&mut ctx).await.unwrap();
    assert_eq!(world.db.ask(state), "disturbed");
    world.module.measure_billers(&mut ctx).await.unwrap();
    assert_eq!(events(&world, "billerFlagged"), "1");
}

// Verifies: PMT-013 (F).
#[expect(
    clippy::disallowed_methods,
    reason = "the test measures how long the customer waits"
)]
#[tokio::test]
async fn a_silent_biller_prepares_nothing_and_is_asked_anew() {
    let (world, id) = crate::bills::world().await;
    set_bill(&world, ACCOUNT, BillFound::Due(bill(ACCOUNT, None, 100)));
    let silent = refused(PaymentError::BillerNoAnswer);
    world.stub.slow.store(2_500, Ordering::Relaxed);
    let started = std::time::Instant::now();
    assert_eq!(check(&world, &id, ACCOUNT).await.unwrap_err(), silent);
    let waited = started.elapsed().as_millis();
    assert!((2_000..2_450).contains(&waited), "{waited} ms");
    world.stub.slow.store(0, Ordering::Relaxed);
    world.stub.down.store(true, Ordering::Relaxed);
    assert_eq!(check(&world, &id, ACCOUNT).await.unwrap_err(), silent);
    let stored = "SELECT (SELECT count(*) FROM payment.bill_lookup) \
                  + (SELECT count(*) FROM payment.purchase)";
    assert_eq!(world.db.ask(stored), "0");
    assert!(world.stub.set(|s| s.asks.is_empty()), "no quote");
    // A biller that goes silent between the check and the payment prepares nothing either.
    world.stub.down.store(false, Ordering::Relaxed);
    let lookup = check(&world, &id, ACCOUNT).await.unwrap().bill.lookup_id;
    world.stub.down.store(true, Ordering::Relaxed);
    assert_eq!(prepare(&world, lookup.as_str()).await.unwrap_err(), silent);
    assert_eq!(world.db.ask(COUNT), "0");
    world.stub.down.store(false, Ordering::Relaxed);
    prepare(&world, lookup.as_str()).await.unwrap();
}

// Verifies: PMT-014 (S).
#[tokio::test]
async fn a_check_of_another_person_or_a_changed_one_opens_nothing() {
    let (world, id) = crate::bills::world().await;
    let theirs = looked_by_another_due(&world, &id).await;
    let expired = refused(PaymentError::BillCheckExpired);
    assert_eq!(prepare(&world, &theirs).await.unwrap_err(), expired);
    let me = world.db.ask("SELECT party_id FROM payment.bill_lookup");
    for change in [
        format!("party_id = '{}'", me.replace('0', "1")),
        "expires_at = now() + interval '30 days'".to_owned(),
        "amount_due = 1".to_owned(),
    ] {
        let statement = format!("UPDATE payment.bill_lookup SET {change}");
        assert!(world.by_hand(&statement).is_err(), "{change}");
    }
    assert!(world.by_hand("DELETE FROM payment.bill_lookup").is_err());
    // One check is one payment: a second key with it does not make another.
    let mine = looked(&world, &id, "87654321", 70).await;
    prepare(&world, &mine).await.unwrap();
    let twice = prepare(&world, &mine).await.unwrap_err();
    assert_eq!(twice, refused(PaymentError::AlreadyBeingPaid));
    assert_eq!(world.db.ask(COUNT), "1");
}

async fn looked_by_another_due(world: &World, id: &str) -> String {
    set_bill(world, ACCOUNT, BillFound::Due(bill(ACCOUNT, None, 70)));
    looked_by_another(world, id, ACCOUNT).await
}

// Verifies: PMT-024.
// Example: PMT-024/a (I).
#[tokio::test]
async fn a_final_refusal_of_the_biller_fails_the_purchase_and_frees_the_bill() {
    let (world, id) = crate::bills::world().await;
    let lookup = looked(&world, &id, ACCOUNT, 42_000).await;
    let first = prepare(&world, &lookup).await.unwrap();
    told(&world, seen(&first, 1, 42_000, MovementNews::Started)).await;
    let while_open = looked(&world, &id, ACCOUNT, 42_000).await;
    assert_eq!(
        prepare(&world, &while_open).await.unwrap_err(),
        refused(PaymentError::AlreadyBeingPaid)
    );
    told(&world, seen(&first, 1, 42_000, MovementNews::Failed)).await;
    assert!(state(&world, first.purchase_id.as_str()).starts_with("failed failed"));
    // Failed is final in the database, and the bill can be paid again.
    let back = "UPDATE payment.purchase SET state = 'succeeded'";
    assert!(world.by_hand(back).is_err());
    let next = looked(&world, &id, ACCOUNT, 42_000).await;
    let second = prepare(&world, &next).await.unwrap();
    assert_ne!(first.purchase_id, second.purchase_id);
    assert_ne!(first.quote.quote_id, second.quote.quote_id);
}

// Verifies: PMT-025 (C).
#[tokio::test]
async fn a_biller_that_repeats_or_mixes_up_answers_has_one_effect() {
    let (world, purchase) = paid().await;
    // An answer about another movement is no answer.
    let foreign = BillerPayment {
        movement_id: "mov_01m8qedc00e008000000000077".to_owned(),
        biller_ref: Some("ref-9".to_owned()),
        official_receipt_no: None,
        token: Some(IssuedToken {
            token: TOKEN.to_owned(),
            units: None,
            deductions: Vec::new(),
        }),
    };
    world
        .stub
        .set(|s| s.payments.insert(MOVEMENT.to_owned(), foreign));
    collect(&world).await;
    let kept = "SELECT (SELECT state FROM payment.token) || coalesce(biller_ref, '-') \
                FROM payment.purchase";
    assert_eq!(world.db.ask(kept), "awaited-");
    gives(&world, TOKEN);
    for _ in 0..3 {
        collect(&world).await;
    }
    assert_eq!(world.db.ask(kept), "readyref-1");
    assert_eq!(events(&world, "tokenReady"), "1");
    assert_eq!(world.stub.set(|s| (s.sent.len(), s.asks.len())), (1, 1));
    let ready = read(&world, Caller::Customer, false, &purchase).await;
    assert_eq!(ready.unwrap().state, PaymentTokenState::Ready);
}

// Verifies: PMT-030 (I).
#[tokio::test]
async fn a_token_is_stored_sealed_and_told_once() {
    let (world, purchase) = paid().await;
    gives(&world, TOKEN);
    collect(&world).await;
    let sealed = "SELECT state || (octet_length(sealed) > 28) \
                  || (position(convert_to('5550', 'UTF8') in sealed) = 0) FROM payment.token";
    assert_eq!(world.db.ask(sealed), "readytruetrue");
    assert_eq!(events(&world, "tokenReady"), "1");
    let shown = read(&world, Caller::Customer, false, &purchase).await;
    assert_eq!(shown.unwrap().token.unwrap().as_str(), TOKEN);
    for statement in [
        "UPDATE payment.token SET sealed = sha256('x') || sha256('y')",
        "UPDATE payment.token SET state = 'awaited', ready_at = NULL, delete_after = NULL, \
         sealed = NULL",
        "DELETE FROM payment.token",
    ] {
        assert!(world.by_hand(statement).is_err(), "{statement}");
    }
}

// Verifies: PMT-031 (F).
#[tokio::test]
async fn a_missing_token_is_asked_for_at_each_interval_and_never_paid_again() {
    let (world, purchase) = paid().await;
    let wait = "SELECT round(extract(epoch FROM next_ask_at - now()) / 5) * 5 \
                FROM payment.purchase";
    // The biller is out of reach in between; it counts as an attempt.
    for (n, seconds) in (0..).zip([5, 30, 120, 600, 1_800, 1_800]) {
        world.stub.down.store(n % 2 == 1, Ordering::Relaxed);
        collect(&world).await;
        let next: i64 = world
            .db
            .ask(wait)
            .split('.')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(next, seconds, "after attempt {n}");
        let shown = read(&world, Caller::Customer, false, &purchase).await;
        assert_eq!(shown.unwrap().state, PaymentTokenState::Awaited);
    }
    world.stub.down.store(false, Ordering::Relaxed);
    gives(&world, TOKEN);
    // Not before its time.
    let mut ctx = world.context();
    world.module.collect_payments(&mut ctx, 10).await.unwrap();
    assert_eq!(events(&world, "tokenReady"), "0");
    collect(&world).await;
    assert_eq!(events(&world, "tokenReady"), "1");
    assert_eq!(world.stub.set(|s| (s.asks.len(), s.sent.len())), (1, 1));
}

// Verifies: PMT-034 (I).
#[tokio::test]
async fn resends_are_counted_over_a_day_and_go_to_the_owner() {
    let (world, purchase) = paid().await;
    let early = again(&world, &purchase).await.unwrap_err();
    assert_eq!(early, refused(PaymentError::TokenNotReady));
    gives(&world, TOKEN);
    collect(&world).await;
    let theirs = world.other::<op::SendToken>();
    assert!(resend(&world, &theirs, &purchase).await.is_err());
    for left in (0..5).rev() {
        assert_eq!(again(&world, &purchase).await.unwrap(), left);
    }
    let limited = refused(PaymentError::ResendLimit);
    assert_eq!(again(&world, &purchase).await.unwrap_err(), limited);
    assert_eq!(world.db.ask("SELECT count(*) FROM payment.resend"), "5");
    assert!(world.by_hand("DELETE FROM payment.resend").is_err());
    let day = |hours: u32| {
        world.age(
            "payment.resend",
            &format!("UPDATE payment.resend SET sent_at = sent_at - interval '{hours} hours'"),
        );
    };
    day(23);
    assert_eq!(again(&world, &purchase).await.unwrap_err(), limited);
    day(2);
    assert_eq!(again(&world, &purchase).await.unwrap(), 4);
    let sent = world.stub.set(|s| s.sent.clone());
    let owner = world
        .db
        .ask("SELECT DISTINCT party_id FROM payment.purchase");
    assert!(sent.iter().all(|(to, _)| *to == owner), "{}", sent.len());
}

// Verifies: PMT-035 (S).
#[tokio::test]
async fn a_name_that_the_biller_gave_is_shown_masked_and_must_be_confirmed() {
    let (world, id) = crate::bills::world().await;
    set_bill(&world, ACCOUNT, BillFound::Due(bill(ACCOUNT, None, 100)));
    world.stub.set(|s| {
        let holder = Holder {
            reference: reference(ACCOUNT),
            name: Some("Abebe Kebede".to_owned()),
        };
        s.holders.insert(reference(ACCOUNT), Some(holder));
    });
    let found = check(&world, &id, ACCOUNT).await.unwrap().bill;
    assert_eq!(found.customer_name_masked.unwrap().as_str(), "A••• K•••");
    let send = async |confirmed: bool| {
        let value = json!({"lookupId": found.lookup_id.as_str(), "nameConfirmed": confirmed,
            "source": {"walletId": WALLET}});
        let admitted = world.call::<op::PrepareBill>(Caller::Customer);
        paying::send(
            &world,
            &admitted,
            PrepareBillRequest::accept(value).unwrap(),
        )
        .await
    };
    let unseen = send(false).await.unwrap_err();
    assert_eq!(unseen, refused(PaymentError::ConfirmationNeeded));
    // The same without the field: silence is no confirmation.
    let silent = wanted(found.lookup_id.as_str(), None, WALLET);
    let admitted = world.call::<op::PrepareBill>(Caller::Customer);
    let silent = paying::send(&world, &admitted, silent).await.unwrap_err();
    assert_eq!(silent, refused(PaymentError::ConfirmationNeeded));
    assert_eq!(world.db.ask(COUNT), "0");
    assert!(world.stub.set(|s| s.asks.is_empty()));
    send(true).await.unwrap();
}

// Verifies: PMT-041 (I).
#[tokio::test]
async fn each_moment_of_a_bill_is_stored_and_told_once() {
    let (world, id) = crate::bills::world().await;
    saved::save(&world, &id, ACCOUNT).await;
    set_bill(
        &world,
        ACCOUNT,
        BillFound::Due(bill(ACCOUNT, Some("a"), 500)),
    );
    let again = || {
        world.age(
            "payment.saved_biller",
            "UPDATE payment.saved_biller SET looked_on = NULL",
        );
    };
    for (day, count) in [
        ("2026-12-01", "1"),
        ("2026-12-03", "1"),
        ("2026-12-04", "2"),
    ] {
        for _ in 0..2 {
            again();
            assert_eq!(saved::remind(&world, day).await, count, "{day}");
        }
    }
    let kept = "SELECT string_agg(moment, ',' ORDER BY moment) FROM payment.reminder";
    assert_eq!(world.db.ask(kept), "before,due");
    let copy = "INSERT INTO payment.reminder (saved_id, bill_key, moment) \
                SELECT saved_id, bill_key, moment FROM payment.reminder LIMIT 1";
    assert!(world.by_hand(copy).is_err());
}

// Verifies: PMT-042 (I).
#[tokio::test]
async fn a_set_up_is_a_mandate_and_the_database_holds_its_terms() {
    let (world, _, saved) = auto::set_up().await;
    let stored = "SELECT concat_ws(' ', state, amount_limit, source_id, mandate_id) \
                  FROM payment.auto_pay";
    let held = format!("active 1000 {WALLET} mnd_01m8qedc00e008000000000001");
    assert_eq!(world.db.ask(stored), held);
    for change in [
        "amount_limit = 5000",
        "source_id = 'wal_01m8qedc00e008000000000009'",
        "mandate_id = 'mnd_01m8qedc00e008000000000009'",
        "reference_hash = sha256('x')",
        "party_id = 'pty_01m8qedc00e008000000000099'",
    ] {
        let statement = format!("UPDATE payment.auto_pay SET {change}");
        assert!(world.by_hand(&statement).is_err(), "{change}");
    }
    assert_eq!(world.db.ask(stored), held);
    // Lower or higher, each change is a new mandate, and the old one ends.
    auto::set(&world, 2, &saved, 800).await.unwrap();
    let mut ctx = world.context();
    world.module.end_mandates(&mut ctx, 10).await.unwrap();
    let mandates = world.stub.set(|s| s.mandates.clone());
    assert_eq!(mandates.values().filter(|active| **active).count(), 1);
    assert!(world.db.ask(stored).ends_with("000002"));
}

// Verifies: PMT-046 (I).
#[tokio::test]
async fn a_paid_run_resets_the_count_and_the_setting_pauses() {
    let (world, _, _) = auto::set_up().await;
    world.stub.rules.lock().unwrap().auto_pay_pause_after = 2;
    let bill_of = async |number: &str, sending: RunSent, news: MovementNews| {
        set_bill(
            &world,
            ACCOUNT,
            BillFound::Due(bill(ACCOUNT, Some(number), 500)),
        );
        world.age(
            "payment.auto_pay",
            "UPDATE payment.auto_pay SET looked_on = NULL",
        );
        auto::at(&world, "2026-12-02", 600);
        auto::notice(&world).await;
        world.stub.set(|s| s.sending = Some(sending));
        for minute in [400, 720, 1_080] {
            auto::at(&world, "2026-12-04", minute);
            auto::run(&world).await;
            if sending == RunSent::Unfunded {
                auto::quotes_end(&world);
            }
            auto::movement_says(&world, news);
            auto::run(&world).await;
        }
        auto::auto_state(&world)
    };
    let (unfunded, taken) = (RunSent::Unfunded, RunSent::Taken);
    assert_eq!(
        bill_of("a", unfunded, MovementNews::Started).await,
        "active 1"
    );
    assert_eq!(
        bill_of("b", taken, MovementNews::Completed).await,
        "active 0"
    );
    assert_eq!(
        bill_of("c", unfunded, MovementNews::Started).await,
        "active 1"
    );
    assert_eq!(
        bill_of("d", unfunded, MovementNews::Started).await,
        "paused 2"
    );
    assert_eq!(auto::events(&world, "autoPayFailed"), "3");
}

// Verifies: PMT-047 (F).
#[tokio::test]
async fn a_pending_run_is_not_attempted_again_however_long_it_takes() {
    let (world, _, _) = auto::set_up().await;
    auto::at(&world, "2026-12-02", 600);
    auto::notice(&world).await;
    auto::at(&world, "2026-12-04", 400);
    auto::run(&world).await;
    assert_eq!(auto::sends(&world), 1);
    // The retry times and the next days pass, and its quote is long over.
    for (day, minute) in [
        ("2026-12-04", 720),
        ("2026-12-04", 1_080),
        ("2026-12-05", 400),
        ("2026-12-09", 720),
    ] {
        end_quotes(&world);
        auto::at(&world, day, minute);
        auto::notice(&world).await;
        auto::run(&world).await;
        assert_eq!(auto::sends(&world), 1, "{day} {minute}");
        assert_eq!(auto::run_state(&world), "submitted 1");
    }
    auto::movement_says(&world, MovementNews::Completed);
    auto::run(&world).await;
    assert_eq!(auto::run_state(&world), "paid paid 1");
    assert_eq!(auto::sends(&world), 1);
}

// Verifies: PMT-050 (C).
#[tokio::test]
async fn the_operator_is_the_one_that_the_check_names_and_no_guess() {
    let world = airtime::world().await;
    let code = async |minor: i64| {
        let done = airtime::top_up(&world, airtime::amount(airtime::OWN, minor)).await;
        done.map(|a| a.operator_code.as_str().to_owned())
    };
    assert_eq!(code(5_000).await.unwrap(), "tele");
    // The same number is now with an operator that sells no airtime here: the prefix is no help.
    world.stub.set(|s| {
        s.operators.get_mut(airtime::OWN).unwrap().code = "elsewhere".to_owned();
    });
    let none = refused(PaymentError::OperatorNotFound);
    assert_eq!(code(5_001).await.unwrap_err(), none);
    world.stub.set(|s| s.operators.clear());
    assert_eq!(code(5_002).await.unwrap_err(), none);
    world.stub.down.store(true, Ordering::Relaxed);
    let silent = refused(PaymentError::BillerNoAnswer);
    assert_eq!(code(5_003).await.unwrap_err(), silent);
    assert_eq!(world.db.ask(COUNT), "1");
}

// Verifies: PMT-053 (C).
#[tokio::test]
async fn a_refusal_that_movement_reports_late_frees_the_top_up() {
    let world = airtime::world().await;
    let first = airtime::top_up(&world, airtime::amount(airtime::OWN, 5_000));
    let first = first.await.unwrap();
    airtime::told(&world, &first, MovementNews::Started).await;
    end_quotes(&world);
    let quote = first.quote.quote_id.to_string();
    let says = |news: MovementNews| {
        let standing = Standing {
            movement: Some((MOVEMENT.to_owned(), news)),
            may_follow: false,
        };
        world
            .stub
            .set(|s| s.standing.insert(quote.clone(), standing));
    };
    let mut ctx = world.context();
    // Not known is not refused: no second top-up is sent.
    says(MovementNews::Started);
    world.module.settle_purchases(&mut ctx, 10).await.unwrap();
    let open = airtime::top_up(&world, airtime::amount(airtime::OWN, 5_000)).await;
    assert_eq!(open.unwrap_err(), refused(PaymentError::AlreadyBeingPaid));
    says(MovementNews::Failed);
    world.module.settle_purchases(&mut ctx, 10).await.unwrap();
    assert!(state(&world, first.purchase_id.as_str()).starts_with("failed failed"));
    let next = airtime::top_up(&world, airtime::amount(airtime::OWN, 5_000)).await;
    assert_ne!(next.unwrap().purchase_id, first.purchase_id);
}

// Verifies: PMT-064 (C).
#[tokio::test]
async fn each_answer_about_a_code_has_its_refusal_and_an_address_is_never_asked_about() {
    let world = World::new().await;
    world.stub.set(|s| {
        s.codes.insert("over".to_owned(), Resolved::NotPayable);
        s.codes.insert("other".to_owned(), Resolved::NotSupported);
        // Even where the part would answer for an address.
        let shop = Resolved::Shop(Box::new(shops::shop(false, Some(7_500))));
        s.codes.insert("https://a.example/x".to_owned(), shop);
    });
    for (code, wanted) in [
        ("over", "CODE_NOT_PAYABLE"),
        ("nobody", "CODE_NOT_PAYABLE"),
        ("other", "CODE_NOT_SUPPORTED"),
        ("https://a.example/x", "CODE_NOT_SUPPORTED"),
    ] {
        let found = shops::outcome(&world, code, json!({})).await;
        assert!(found.contains(wanted), "{code}: {found}");
    }
    assert_eq!(shops::purchases(&world), "0");
}

// Verifies: PMT-080 (F).
#[tokio::test]
async fn an_unconfirmed_debit_is_refused_at_the_network_even_after_an_outage() {
    let world = World::new().await;
    announce(&world, said("a", "p1", "Water Board", 4_000, "2026-12-01")).await;
    world.stub.set(|s| s.network_lost = 2);
    let news = |what: DebitNews| {
        let all = world.stub.set(|s| s.debit_news.clone());
        all.iter().filter(|n| **n == what).count()
    };
    for _ in 0..5 {
        debits::run(&world).await;
    }
    assert_eq!(states(&world), "a:refused/no_mandate");
    // Told to the network until it has heard it, and to the customer once.
    let told = world.stub.set(|s| s.refused_at_network.clone());
    assert_eq!(told.len(), 3, "{told:?}");
    assert!(told.iter().all(|one| *one == told[0]));
    assert_eq!((news(DebitNews::Confirm), news(DebitNews::Refused)), (1, 1));
    // A confirmation after the refusal opens the next debit, not this one.
    confirm(&world, "Water Board", 1).await;
    debits::run(&world).await;
    assert_eq!(states(&world), "a:refused/no_mandate");
    assert!(world.stub.set(|s| s.debits.is_empty()));
}

// Verifies: PMT-081 (F).
#[tokio::test(flavor = "multi_thread")]
async fn jobs_side_by_side_and_lost_answers_execute_a_debit_once() {
    let world = World::new().await;
    announce(
        &world,
        said("a", "p1", "Power Company", 4_000, "2026-12-01"),
    )
    .await;
    confirm(&world, "Power Company", 1).await;
    world.stub.set(|s| s.debit_lost = 3);
    for _ in 0..4 {
        let (mut one, mut two) = (world.context(), world.context());
        let done = tokio::join!(
            world.module.run_debits(&mut one, 100),
            world.module.run_debits(&mut two, 100)
        );
        drop(done);
        // The network brings it again.
        let again = said("a", "p1", "Power Company", 4_000, "2026-12-01");
        assert!(!announce(&world, again).await);
    }
    assert_eq!(states(&world), "a:executed");
    let sent = world.stub.set(|s| s.debits.clone());
    assert!(sent.len() >= 4 && sent.iter().all(|key| *key == sent[0]));
    assert_eq!(events(&world, "debitExecuted"), "1");
}

// Verifies: PMT-084 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_return_whose_answer_is_lost_is_finished_with_the_same_key() {
    let world = World::new().await;
    announce(&world, said("a", "p1", "One Club", 4_000, "2026-12-01")).await;
    confirm(&world, "One Club", 1).await;
    debits::run(&world).await;
    let debit = list(&world).await["debits"][0]["debitId"].clone();
    world.stub.set(|s| s.return_lost = 2);
    assert!(reclaim(&world, &debit).await.is_err());
    // It is claimed: the network cannot give it back as well.
    let mut ctx = world.context();
    assert!(!world.module.debit_given_back(&mut ctx, "a").await.unwrap());
    debits::run(&world).await;
    assert_eq!(states(&world), "a:executed");
    debits::run(&world).await;
    assert_eq!(states(&world), "a:given_back");
    let given = reclaim(&world, &debit).await.unwrap();
    assert_eq!(given, "PAYMENT_DEBIT_STATE_GIVEN_BACK");
    let returns = world.stub.set(|s| s.returns.clone());
    assert_eq!(returns.len(), 3);
    assert!(returns.iter().all(|key| *key == returns[0]));
}

// Verifies: PMT-085 (F).
#[tokio::test]
async fn a_debit_without_funds_is_refused_with_its_code_and_was_told_before() {
    let world = World::new().await;
    let coming = said("a", "p1", "Power Company", 4_000, "2026-12-02");
    announce(&world, coming).await;
    confirm(&world, "Power Company", 1).await;
    world.stub.set(|s| {
        s.available = Some(10);
        s.debit_unfunded = true;
    });
    world
        .stub
        .set(|s| s.notice_until = Some("2026-12-02".to_owned()));
    debits::run(&world).await;
    debits::run(&world).await;
    let news = || world.stub.set(|s| s.debit_news.clone());
    let missing = news().iter().filter(|n| **n == DebitNews::Missing).count();
    assert_eq!((missing, states(&world).as_str()), (1, "a:announced"));
    assert!(
        world.stub.set(|s| s.debits.is_empty()),
        "not before its day"
    );
    // Its day has come.
    world.age(
        "payment.debit",
        "UPDATE payment.debit SET day = '2026-12-01'",
    );
    world.stub.set(|s| s.network_lost = 1);
    for _ in 0..4 {
        debits::run(&world).await;
    }
    assert_eq!(states(&world), "a:refused/funds");
    let told = world.stub.set(|s| s.refused_at_network.clone());
    assert_eq!(told.len(), 2, "until the network has heard it: {told:?}");
    assert!(told[0].1.starts_with("WLT-"), "{told:?}");
    assert_eq!(world.stub.set(|s| s.debits.len()), 1, "asked for once");
    let refused = news().iter().filter(|n| **n == DebitNews::Refused).count();
    assert_eq!(refused, 1);
}
