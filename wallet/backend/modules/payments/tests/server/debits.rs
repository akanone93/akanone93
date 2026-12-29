// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Direct debits: what may charge an account, once, and how it comes back.

use kit_contract::testing::PERSON;
use kit_contract::{Admitted, Channel, Declared, Wire};
use kit_db::Cause;
use kit_ids::{CalendarDate, PartyId};
use payments::*;
use serde_json::{Value, json};

use crate::stubs::{money, rules};
use crate::world::World;

/// A debit of this payee, due on this day of December.
pub(crate) fn said(
    reference: &str,
    payee: &str,
    name: &str,
    amount: i64,
    day: &str,
) -> DebitAnnouncement {
    DebitAnnouncement {
        external_ref: reference.to_owned(),
        account: "acct-1".to_owned(),
        payee_id: payee.to_owned(),
        payee_name: name.to_owned(),
        mandate_ref: "umr-1".to_owned(),
        amount: money(amount),
        day: CalendarDate::parse(day).unwrap(),
        most: 5_000,
        rhythm: "month".to_owned(),
        ends: None,
    }
}

pub(crate) async fn announce(world: &World, debit: DebitAnnouncement) -> bool {
    let mut ctx = world.context();
    world.module.announce_debit(&mut ctx, &debit).await.unwrap()
}

pub(crate) async fn run(world: &World) {
    let mut ctx = world.context();
    world.module.run_debits(&mut ctx, 100).await.unwrap();
}

fn session<O: Declared>(world: &World) -> Admitted<O> {
    world.person::<O>(Channel::App, None)
}

pub(crate) async fn list(world: &World) -> Value {
    let request = ListDebitsRequest::accept(json!({})).unwrap();
    let mut ctx = world.context();
    let admitted = session::<op::ListDebits>(world);
    let listed = world.module.list_debits(&mut ctx, &admitted, request).await;
    listed.unwrap().write()
}

/// Confirms the mandate of the payee with this name.
pub(crate) async fn confirm(world: &World, name: &str, approval: u32) {
    let listed = list(world).await;
    let payees = listed["payees"].as_array().unwrap();
    let payee = payees.iter().find(|p| p["name"] == name).unwrap();
    let request = json!({ "mandateId": payee["mandateId"], "accept": true });
    let request = AnswerDebitMandateRequest::accept(request).unwrap();
    let admitted = world.approved::<op::AnswerDebitMandate>(approval, "mandate");
    let mut ctx = world.context();
    let done = world
        .module
        .answer_debit_mandate(&mut ctx, &admitted, request);
    assert!(done.await.is_ok());
}

/// State and reason of each debit, by reference.
pub(crate) fn states(world: &World) -> String {
    world.db.ask(
        "SELECT coalesce(string_agg(external_ref || ':' || state || coalesce('/' || reason, ''), \
           ' ' ORDER BY external_ref), '') FROM payment.debit",
    )
}

pub(crate) async fn reclaim(world: &World, debit: &Value) -> Result<String, String> {
    let request = json!({ "debitId": debit });
    let request = ReclaimDebitRequest::accept(request).unwrap();
    let admitted = session::<op::ReclaimDebit>(world);
    let mut ctx = world.context();
    let done = world
        .module
        .reclaim_debit(&mut ctx, &admitted, request)
        .await;
    done.map(|d| d.write()["debit"]["state"].as_str().unwrap().to_owned())
        .map_err(|e| format!("{e:?}"))
}

// Verifies: PMT-080, PMT-081.
// Example: PMT-081/a (I).
#[tokio::test]
async fn a_mandate_lets_one_debit_through_within_its_terms() {
    let world = World::new().await;
    assert!(
        announce(
            &world,
            said("a", "p1", "Power Company", 4_000, "2026-12-01")
        )
        .await
    );
    assert!(
        !announce(
            &world,
            said("a", "p1", "Power Company", 4_000, "2026-12-01")
        )
        .await
    );
    let mut ctx = world.context();
    let changed = said("a", "p1", "Power Company", 4_001, "2026-12-01");
    assert!(
        world
            .module
            .announce_debit(&mut ctx, &changed)
            .await
            .is_err()
    );
    confirm(&world, "Power Company", 1).await;
    announce(
        &world,
        said("b", "p1", "Power Company", 5_001, "2026-12-01"),
    )
    .await;
    announce(&world, said("c", "p1", "Power Company", 100, "2026-12-01")).await;
    world.stub.set(|s| s.debit_lost = 1);
    run(&world).await;
    run(&world).await;
    run(&world).await;
    let sent = world.stub.set(|s| s.debits.clone());
    let found = states(&world);
    assert!(found.contains("b:refused/above"), "{found}");
    assert_eq!(found.matches(":executed").count(), 1, "{found}");
    assert_eq!(found.matches("/rhythm").count(), 1, "{found}");
    assert_eq!(sent.len(), 2, "one unknown answer and one repeat");
    assert_eq!(sent[0], sent[1], "with the same key");
    let refused = world.stub.set(|s| s.refused_at_network.len());
    assert_eq!(refused, 2);
}

// Verifies: PMT-080, PMT-082, PMT-085.
// Example: PMT-082/a (I).
#[tokio::test]
async fn without_a_mandate_a_debit_is_refused_unless_the_pack_obliges() {
    let world = World::new().await;
    announce(&world, said("a", "p1", "Water Board", 4_000, "2026-12-01")).await;
    run(&world).await;
    assert_eq!(states(&world), "a:refused/no_mandate");
    assert_eq!(world.stub.set(|s| s.debits.len()), 0);
    let mut obliged = rules();
    obliged.debits_without_confirmation = true;
    obliged.debit_max = 5_000;
    *world.stub.rules.lock().unwrap() = obliged;
    announce(&world, said("b", "p1", "Water Board", 4_000, "2026-12-01")).await;
    announce(&world, said("c", "p1", "Water Board", 1_001, "2026-12-01")).await;
    run(&world).await;
    let found = states(&world);
    assert_eq!(found.matches(":executed").count(), 1, "{found}");
    assert_eq!(
        found.matches("/above").count(),
        1,
        "the sum of the day: {found}"
    );
    // The money for a coming debit is missing: the customer is told before.
    world.stub.set(|s| s.available = Some(10));
    announce(&world, said("d", "p1", "Water Board", 4_000, "2026-12-02")).await;
    run(&world).await;
    run(&world).await;
    let news = world.stub.set(|s| s.debit_news.clone());
    let missing = news.iter().filter(|n| **n == DebitNews::Missing).count();
    assert_eq!(missing, 1);
    assert!(news.contains(&DebitNews::Executed) && news.contains(&DebitNews::Refused));
    let told = world.stub.set(|s| s.debit_told.clone());
    let one = (PERSON.to_owned(), 4_000, "2026-12-01".to_owned());
    assert_eq!(told, [one], "told once, to the payer, with the amount");
}

// Verifies: PMT-082.
#[tokio::test]
async fn a_customer_lowers_the_largest_debit_and_never_raises_it() {
    let world = World::new().await;
    let mut obliged = rules();
    obliged.debits_without_confirmation = true;
    obliged.debit_max = 5_000;
    *world.stub.rules.lock().unwrap() = obliged;
    world
        .stub
        .set(|s| (s.own_debit_max, s.own_debit_lost) = (Some(3_000), 1));
    announce(&world, said("a", "p1", "Water Board", 3_000, "2026-12-01")).await;
    run(&world).await;
    let waits = states(&world);
    assert!(
        !waits.contains("executed") && !waits.contains("refused"),
        "{waits}"
    );
    assert_eq!(
        world.stub.set(|s| s.debits.len()),
        0,
        "unknown is not a yes"
    );
    run(&world).await;
    assert_eq!(states(&world), "a:executed");
    // The day is used up for this customer, though the institution would allow more.
    announce(&world, said("b", "p1", "Water Board", 1, "2026-12-01")).await;
    run(&world).await;
    assert_eq!(states(&world), "a:executed b:refused/above");
    // A choice above the setting of the institution counts as that setting.
    world.stub.set(|s| s.own_debit_max = Some(1_000_000));
    announce(&world, said("c", "p1", "Water Board", 5_001, "2026-12-01")).await;
    run(&world).await;
    assert!(
        states(&world).ends_with("c:refused/above"),
        "{}",
        states(&world)
    );
}

// Verifies: PMT-083 (S).
#[tokio::test]
async fn a_block_needs_no_approval_and_lifting_it_does() {
    let world = World::new().await;
    announce(&world, said("a", "p1", "Gym Club", 1_000, "2026-12-01")).await;
    confirm(&world, "Gym Club", 1).await;
    let payee = list(&world).await["payees"][0]["payeeId"].clone();
    let request = BlockDebitsRequest::accept(json!({ "payeeId": payee })).unwrap();
    let admitted = session::<op::BlockDebits>(&world);
    let mut ctx = world.context();
    let (module, admitted, request) = (&world.module, &admitted, &request);
    let done = ctx
        .transaction_boxed(Cause::operation("payment.BlockDebits"), |tx| {
            Box::pin(async move {
                let answer = module.block_debits(tx, admitted, request.clone()).await;
                Ok::<_, kit_db::DbError>(answer.is_ok())
            })
        })
        .await;
    assert!(done.unwrap(), "blocked");
    // The same payee under a new number stays blocked.
    announce(&world, said("b", "p2", "GYM CLUB", 100, "2026-12-01")).await;
    run(&world).await;
    assert_eq!(states(&world), "a:refused/blocked b:refused/blocked");
    for statement in [
        "UPDATE payment.debit SET sent = true, class = 'mandate' WHERE external_ref = 'a'",
        "UPDATE payment.debit_payee SET state = 'allowed', approval_id = 'apr_x'",
        "UPDATE payment.debit_payee SET state = 'asked'",
        "INSERT INTO payment.debit_choice (party_id, mode) VALUES \
         ('pty_01jv000000e00800000000000t', 'off'); UPDATE payment.debit_choice SET mode = 'all'",
    ] {
        assert!(world.by_hand(statement).is_err(), "{statement}");
    }
}

// Verifies: PMT-084.
// Example: PMT-084/a (I).
#[tokio::test]
async fn an_executed_debit_comes_back_once_and_in_time() {
    let world = World::new().await;
    for (reference, name) in [("a", "One Club"), ("b", "Two Club"), ("c", "Red Club")] {
        announce(
            &world,
            said(reference, reference, name, 4_000, "2026-12-01"),
        )
        .await;
    }
    for (approval, name) in [(1, "One Club"), (2, "Two Club"), (3, "Red Club")] {
        confirm(&world, name, approval).await;
    }
    run(&world).await;
    let listed = list(&world).await;
    let debits = listed["debits"].as_array().unwrap();
    let of =
        |name: &str| debits.iter().find(|d| d["payeeName"] == name).unwrap()["debitId"].clone();
    let (one, two, red) = (of("One Club"), of("Two Club"), of("Red Club"));
    let (first, second) = tokio::join!(reclaim(&world, &one), reclaim(&world, &one));
    assert_eq!(first.unwrap(), "PAYMENT_DEBIT_STATE_GIVEN_BACK");
    assert_eq!(second.unwrap(), "PAYMENT_DEBIT_STATE_GIVEN_BACK");
    let returns = world.stub.set(|s| s.returns.clone());
    assert!(
        returns.windows(2).all(|pair| pair[0] == pair[1]),
        "one key: one return"
    );
    // The network gave the second back: the customer cannot have it again.
    let mut ctx = world.context();
    assert!(world.module.debit_given_back(&mut ctx, "b").await.unwrap());
    assert!(!world.module.debit_given_back(&mut ctx, "a").await.unwrap());
    assert!(reclaim(&world, &two).await.is_err());
    // The period of the third has passed.
    world.age(
        "payment.debit",
        "UPDATE payment.debit SET reclaim_until = '2026-11-30' WHERE external_ref = 'c'",
    );
    assert!(
        reclaim(&world, &red)
            .await
            .unwrap_err()
            .contains("DEBIT_NOT_RECLAIMABLE")
    );
    let after = "UPDATE payment.debit SET claimed_on = '2026-12-01' WHERE external_ref = 'c'";
    assert!(
        world.by_hand(after).is_err(),
        "the database holds the period"
    );
}

// Verifies: PMT-081, PMT-083 (S).
#[tokio::test]
async fn end_number_day_and_name_of_a_debit_must_fit() {
    let world = World::new().await;
    let mut first = said("a", "p1", "News Club", 100, "2026-12-01");
    first.ends = Some(CalendarDate::parse("2026-12-02").unwrap());
    announce(&world, first).await;
    confirm(&world, "News Club", 1).await;
    let mut other = said("b", "p1", "News Club", 100, "2026-12-01");
    other.mandate_ref = "umr-2".to_owned();
    announce(&world, other).await;
    announce(&world, said("c", "p1", "News Club", 100, "2027-01-05")).await;
    // A day that has passed is not taken: the sums of a day are counted once.
    let mut ctx = world.context();
    let past = said("d", "p1", "News Club", 100, "2026-11-30");
    assert!(world.module.announce_debit(&mut ctx, &past).await.is_err());
    run(&world).await;
    let why = world.db.ask(
        "SELECT payment.debit_reason(id, 'mandate', 0) FROM payment.debit WHERE external_ref = 'c'",
    );
    assert_eq!(why, "ended");
    assert!(states(&world).starts_with("a:executed b:refused/number c:announced"));
    // The blocked name with a point and spaces is the same name, even where the pack obliges.
    let statement = "UPDATE payment.debit_payee SET state = 'blocked'";
    assert!(world.by_hand(statement).is_ok());
    let mut obliged = rules();
    obliged.debits_without_confirmation = true;
    *world.stub.rules.lock().unwrap() = obliged;
    announce(&world, said("e", "p9", "NEWS  CLUB.", 100, "2026-12-01")).await;
    run(&world).await;
    assert!(
        states(&world).ends_with("e:refused/blocked"),
        "{}",
        states(&world)
    );
}

// Verifies: PMT-081, PMT-085 (C).
#[tokio::test]
async fn the_network_hears_its_code_and_the_calendar_decides_the_notice() {
    let world = World::new().await;
    let coming = said("e", "p1", "Power Company", 4_000, "2026-12-07");
    assert!(announce(&world, coming).await);
    let above = said("f", "p1", "Power Company", 5_001, "2026-12-01");
    assert!(announce(&world, above).await);
    run(&world).await;
    let told = world.stub.set(|s| s.refused_at_network.clone());
    assert!(
        told.contains(&("f".to_owned(), "WLT-1121".to_owned())),
        "{told:?}"
    );
    let missing = |world: &World| {
        let news = world.stub.set(|s| s.debit_news.clone());
        news.iter().filter(|n| **n == DebitNews::Missing).count()
    };
    // The money goes, days before the debit of `e`.
    world.stub.set(|s| s.available = Some(10));
    run(&world).await;
    assert_eq!(missing(&world), 0, "not yet due");
    // One business day ahead is the 7th in this calendar.
    world
        .stub
        .set(|s| s.notice_until = Some("2026-12-07".to_owned()));
    run(&world).await;
    run(&world).await;
    assert_eq!(missing(&world), 1);
}

// Verifies: PMT-083 (I).
#[tokio::test]
async fn closing_a_party_ends_its_debit_mandates() {
    let world = World::new().await;
    announce(
        &world,
        said("g", "p1", "Power Company", 4_000, "2026-12-07"),
    )
    .await;
    confirm(&world, "Power Company", 1).await;
    let mandate = world.db.ask("SELECT mandate_id FROM payment.debit_payee");
    let mut ctx = world.context();
    let party = PartyId::parse(PERSON).unwrap();
    world.module.close_party(&mut ctx, party).await.unwrap();
    assert_eq!(world.stub.set(|s| s.ended.clone()), [mandate]);
    let found = world.db.ask(
        "SELECT (SELECT state FROM payment.debit_payee) || (SELECT mode FROM payment.debit_choice)",
    );
    assert_eq!(found, "blockedoff");
    announce(&world, said("h", "p1", "Power Company", 100, "2026-12-01")).await;
    run(&world).await;
    assert!(states(&world).contains("h:refused/"), "{}", states(&world));
    assert!(world.stub.set(|s| s.debits.is_empty()));
}

/// Runs `first` in a transaction of the module's own role that commits only after two seconds,
/// and `then` while it is still open.
fn while_open<T>(world: &World, first: &str, then: impl Future<Output = T>) -> T {
    let handle = tokio::runtime::Handle::current();
    let slow = format!("{first}; SELECT pg_sleep(2)");
    tokio::task::block_in_place(|| {
        std::thread::scope(|scope| {
            let held = scope.spawn(|| world.by_hand(&slow));
            let asleep = "SELECT count(*) FROM pg_stat_activity \
                          WHERE wait_event = 'PgSleep' AND datname = current_database()";
            while world.db.ask(asleep) == "0" {
                assert!(
                    !held.is_finished(),
                    "the first transaction did not stay open"
                );
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            let done = handle.block_on(then);
            held.join().unwrap().unwrap();
            done
        })
    })
}

/// Two payees with a confirmed mandate and one due debit each; `a` comes first in the work.
async fn two_due(world: &World) {
    for (reference, payee, name) in [("a", "p1", "Power Company"), ("b", "p2", "Water Company")] {
        let debit = said(reference, payee, name, 1_000, "2026-12-01");
        assert!(announce(world, debit).await);
    }
    confirm(world, "Power Company", 1).await;
    confirm(world, "Water Company", 2).await;
}

// Verifies: PMT-083 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_block_that_commits_during_a_claim_stops_that_debit_and_no_other() {
    let world = World::new().await;
    two_due(&world).await;
    let block = "UPDATE payment.debit_payee SET state = 'blocked' WHERE payee_hash = \
                 (SELECT payee_hash FROM payment.debit WHERE external_ref = 'a')";
    let mut ctx = world.context();
    let ran = while_open(&world, block, world.module.run_debits(&mut ctx, 100));
    assert!(ran.is_err(), "the guard refused the claim");
    assert_eq!(states(&world), "a:announced b:executed");
    assert_eq!(world.stub.set(|s| s.debits.len()), 1);
    run(&world).await;
    assert_eq!(states(&world), "a:refused/blocked b:executed");
    assert_eq!(world.stub.set(|s| s.debits.len()), 1);
}

// Verifies: PMT-083 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_block_waits_for_a_claim_that_is_on_its_way() {
    let world = World::new().await;
    two_due(&world).await;
    let claim = "UPDATE payment.debit SET sent = true, class = 'mandate', cap = 0, mandate_id = \
                 (SELECT p.mandate_id FROM payment.debit_payee p \
                  WHERE p.payee_hash = debit.payee_hash) WHERE external_ref = 'a'";
    let listed = list(&world).await;
    let payees = listed["payees"].as_array().unwrap();
    let payee = payees
        .iter()
        .find(|p| p["name"] == "Power Company")
        .unwrap();
    let request = json!({ "payeeId": payee["payeeId"] });
    let request = BlockDebitsRequest::accept(request).unwrap();
    let admitted = session::<op::BlockDebits>(&world);
    let mut ctx = world.context();
    let (module, admitted, request) = (&world.module, &admitted, &request);
    let blocking = ctx.transaction_boxed(Cause::operation("payment.BlockDebits"), |tx| {
        Box::pin(async move {
            let answer = module.block_debits(tx, admitted, request.clone()).await;
            Ok::<_, kit_db::DbError>(answer.is_ok())
        })
    });
    assert!(while_open(&world, claim, blocking).unwrap(), "blocked");
    // Read after the block returned: it waited for the claim to commit.
    let sent = "SELECT sent FROM payment.debit WHERE external_ref = 'a'";
    assert_eq!(world.db.ask(sent), "t");
}
