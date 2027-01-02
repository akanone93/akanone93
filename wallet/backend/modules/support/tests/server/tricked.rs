// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Customers who paid because of a deception: one case, the bounds of the law, and no loss
//! that is paid twice.

use kit_ids::{DisputeId, Instant, MovementId};
use kit_money::Money;
use serde_json::json;
use support::{Alert, SupportDispute, SupportError, TrickedRule, op};

use crate::calls::{invalid, own};
use crate::decisions::signed;
use crate::disputes::{mov, movement_number, xaf};
use crate::world::{CLERK, CUSTOMER, Result, T, World, code, request, write};

/// The values of the place `XU`.
fn xu() -> TrickedRule {
    let reasons = ["own_fraud", "gross_negligence", "late_report"];
    TrickedRule {
        refund: true,
        report_days: Some(90),
        refund_hours: Some(48),
        refund_max: Some(xaf(8_500_000)),
        excess_max: Some(xaf(10_000)),
        receiver_share: 50,
        refusal_reasons: reasons.map(code).to_vec(),
    }
}

/// The records of a payment at which the institution did everything right.
const FAULTLESS: [&str; 3] = ["name_check", "warnings", "alerts"];

impl World {
    async fn place(law: TrickedRule, sent: &[(u8, i64)]) -> Self {
        let world = Self::new().await;
        {
            let mut state = world.stub.state();
            state.settings.disputes.tricked = law;
            state.dispute.records = FAULTLESS.to_vec();
            let sent = sent
                .iter()
                .map(|(n, minor)| (movement_number(*n), xaf(*minor)));
            state.dispute.sent = sent.collect();
        }
        world
    }

    async fn tricked(&self, key: u8, payments: &[u8]) -> Result<SupportDispute> {
        let (first, others) = payments.split_first().unwrap();
        let others: Vec<String> = others
            .iter()
            .map(|n| movement_number(*n).to_string())
            .collect();
        let asked = json!({"movementId": movement_number(*first).to_string(),
            "kind": "tricked", "relatedMovementIds": others});
        let asked = request::<op::OpenDispute>(&asked);
        write!(self, OpenDispute, open_dispute, CUSTOMER, key, asked).map(|a| a.dispute)
    }

    async fn back(&self, reference: u8, payment: u8, minor: i64) -> bool {
        let mut ctx = self.context();
        let (reference, payment) = (movement_number(reference), movement_number(payment));
        let done = self
            .module
            .money_returned(&mut ctx, reference, payment, xaf(minor));
        done.await.is_ok()
    }

    async fn paid(&self, key: u8, id: DisputeId, minor: i64) -> Result<SupportDispute> {
        self.settle(signed(CLERK, true, key), id, "adjustment", minor)
            .await
    }

    fn claim(&self, id: DisputeId, payment: u8) -> Option<Money> {
        let state = self.stub.state();
        let key = (id, movement_number(payment));
        state.dispute.claims.get(&key).map(|c| c.amount)
    }

    fn against(&self) -> i64 {
        let state = self.stub.state();
        state
            .dispute
            .against
            .values()
            .map(|c| c.amount.minor_units())
            .sum()
    }
}

/// The words of a statement, as the interface sends them.
fn said(statement: &support::SupportStatement) -> String {
    kit_contract::Wire::write(statement).to_string()
}

// Example: SUP-094/a.
#[tokio::test]
async fn a_place_without_a_refund_takes_the_case_and_staff_decide() {
    let world = World::place(TrickedRule::default(), &[(1, 90_000)]).await;
    // Not even a rule for the kind is needed.
    let made = world.tricked(1, &[1]).await.unwrap();
    assert_eq!(made.kind.as_str(), "tricked");
    assert_ne!(made.number.as_str(), "");
    world.work().await;
    assert_eq!(world.told_of("number_and_date"), 1);
    // One person never refuses, however small the amount is.
    let alone = world
        .settle(signed(CLERK, false, 2), made.dispute_id, "refused", 0)
        .await;
    assert!(alone.is_err(), "{alone:?}");
    let two = signed(CLERK, true, 3);
    let done = world
        .settle(two, made.dispute_id, "refused", 0)
        .await
        .unwrap();
    let words = done.statements.last().unwrap();
    let words = said(words);
    for part in ["reason: proof", "proof: care, name_check", "The ombudsman"] {
        assert!(words.contains(part), "{words}");
    }
}

// Example: SUP-096/a.
#[tokio::test]
async fn two_payments_of_one_deception_have_one_excess_and_one_limit() {
    let world = World::place(xu(), &[(1, 6_000_000), (4, 4_000_000)]).await;
    let made = world.tricked(1, &[1, 4]).await.unwrap();
    assert_eq!(made.amount, xaf(10_000_000));
    // Neither payment has a second case, of this kind or another.
    own(
        world.tricked(2, &[4]).await,
        SupportError::DisputeAlreadyOpen,
    );
    let twice = world.open(CUSTOMER, 3, 4, "not_me").await;
    assert!(twice.is_err(), "{twice:?}");
    world.work().await;
    for wrong in [8_489_999, 8_500_001, 10_000_000] {
        let answer = world.paid(4, made.dispute_id, wrong).await;
        invalid(answer, "amount");
    }
    let done = world.paid(5, made.dispute_id, 8_490_000).await.unwrap();
    let words = said(done.statements.last().unwrap());
    for part in [
        "loss 10000000",
        "most: 8500000",
        "excess: 10000",
        "paid: 8490000",
    ] {
        assert!(words.contains(part), "{part}: {words}");
    }
    world.work().await;
    world.work().await;
    assert_eq!(world.money(), "adjustment 1 8490000 done t");
    let within = "SELECT execution_due_at <= decided_at + interval '48 hours'
        FROM support.dispute";
    assert_eq!(world.number(within), "t");
    // The other institutions owe their half of what was borne for each payment.
    assert_eq!(world.claim(made.dispute_id, 1), Some(xaf(3_000_000)));
    assert_eq!(world.claim(made.dispute_id, 4), Some(xaf(1_245_000)));
}

// Example: SUP-097/a.
#[tokio::test]
async fn a_recall_lowers_the_claim_and_leaves_the_refund() {
    let mut law = xu();
    law.excess_max = None;
    let world = World::place(law, &[(1, 20_000)]).await;
    let made = world.tricked(1, &[1]).await.unwrap();
    world.work().await;
    // The refund does not wait for settlement.
    world.stub.state().dispute.settles = false;
    world.paid(2, made.dispute_id, 20_000).await.unwrap();
    world.work().await;
    assert_eq!(world.money(), "adjustment 1 20000 done t");
    assert_eq!(world.claim(made.dispute_id, 1), None);
    world.stub.state().dispute.settles = true;
    world.work().await;
    assert_eq!(world.claim(made.dispute_id, 1), Some(xaf(10_000)));
    assert!(world.back(50, 1, 8_000).await);
    assert!(world.back(50, 1, 8_000).await, "a repeat changes nothing");
    world.work().await;
    // The loss that is left is 120.00, the claim 60.00; the customer keeps 200.00.
    assert_eq!(world.claim(made.dispute_id, 1), Some(xaf(6_000)));
    assert_eq!(world.against(), 8_000);
    assert_eq!(world.told_of("return_set_against"), 1);
    assert_eq!(world.money(), "adjustment 1 20000 done t");
    // More than was paid never comes back.
    assert!(!world.back(51, 1, 12_001).await);
    // A payment without a case is nobody's business here.
    assert!(world.back(52, 9, 5).await);
}

// Example: SUP-099/a.
#[tokio::test]
async fn a_failing_of_the_institution_forbids_the_reason_of_negligence() {
    for (records, allowed) in [
        (
            vec![
                "name_check",
                "warnings",
                "alerts",
                "care",
                "warning_missing",
            ],
            false,
        ),
        (vec!["name_check", "alerts", "care"], false),
        (
            vec!["name_check", "warnings", "alerts", "care", "more_care"],
            false,
        ),
        (FAULTLESS.to_vec(), true),
    ] {
        let world = World::place(xu(), &[(1, 90_000)]).await;
        world.stub.state().dispute.records.clone_from(&records);
        let made = world.tricked(1, &[1]).await.unwrap();
        world.work().await;
        let missing =
            "SELECT count(*) FROM support.dispute_evidence WHERE kind = 'warning_missing'";
        let shown = usize::from(records.contains(&"warning_missing"));
        assert_eq!(world.number(missing), shown.to_string());
        let why = ("refused", "gross_negligence");
        let two = signed(CLERK, true, 2);
        let answer = world.settle_for(two, made.dispute_id, why, 0).await;
        assert_eq!(answer.is_ok(), allowed, "{records:?} {answer:?}");
        if !allowed {
            // By hand the database says no as well.
            let by_hand = "UPDATE support.dispute SET state = 'decided', round = 1,
                 result = 'refused', result_amount = 0, reason_code = 'gross_negligence',
                 decided_by = 'stf_x', decided_second = 'stf_y', step_by = 'x',
                 appeal_window = interval '30 days'";
            let why = world.refusal(by_hand);
            assert!(why.contains("the institution failed"), "{why}");
        }
    }
}

// Verifies: SUP-099 (S).
#[tokio::test]
async fn a_person_who_needs_more_care_is_never_called_negligent() {
    let place = || World::place(xu(), &[(1, 90_000), (4, 5_000)]);
    let why = ("refused", "gross_negligence");
    let words = "SELECT string_agg(DISTINCT kind, ' ' ORDER BY kind)
        FROM support.dispute_evidence WHERE kind LIKE '%care'";
    let world = place().await;
    // The word of any other part does not stand for the mark.
    world.stub.state().dispute.records = vec!["name_check", "warnings", "alerts", "care"];
    world.stub.state().dispute.care = Some(true);
    let made = world.tricked(1, &[1, 4]).await.unwrap();
    world.work().await;
    assert_eq!(world.number(words), "more_care");
    let two = signed(CLERK, true, 2);
    let answer = world.settle_for(two, made.dispute_id, why, 0).await;
    assert!(answer.is_err(), "{answer:?}");
    // Not known is not "no": the case waits, and after its time the reason stays closed.
    let world = place().await;
    world.stub.state().dispute.care = None;
    let made = world.tricked(1, &[1]).await.unwrap();
    world.work().await;
    let state = "SELECT state FROM support.dispute";
    assert_eq!(world.number(state), "collecting");
    world.stub.state().dispute.care = Some(false);
    world.work().await;
    assert_eq!(world.number(state), "deciding");
    assert_eq!(world.number(words), "care");
    let two = signed(CLERK, true, 2);
    let answer = world.settle_for(two, made.dispute_id, why, 0).await;
    assert!(answer.is_ok(), "{answer:?}");
}

#[tokio::test]
async fn only_the_reasons_of_the_law_refuse_and_a_report_in_time_is_never_late() {
    let world = World::place(xu(), &[(1, 90_000)]).await;
    let made = world.tricked(1, &[1]).await.unwrap();
    world.work().await;
    for reason in ["late_report", "no_interest"] {
        let two = signed(CLERK, true, 2);
        let answer = world
            .settle_for(two, made.dispute_id, ("refused", reason), 0)
            .await;
        invalid(answer, "reasonCode");
    }
    let two = signed(CLERK, true, 3);
    let own_fraud = world
        .settle_for(two, made.dispute_id, ("refused", "own_fraud"), 0)
        .await;
    assert!(own_fraud.is_ok(), "{own_fraud:?}");
}

#[tokio::test]
async fn a_late_report_is_taken_and_may_be_refused_for_that() {
    let world = World::place(xu(), &[(1, 90_000)]).await;
    let old = Instant::parse(T).unwrap().unix_millis() - 100 * 86_400_000;
    world.stub.state().dispute.movement.created_at = Instant::from_unix_millis(old).unwrap();
    let made = world.tricked(1, &[1]).await.unwrap();
    world.work().await;
    let two = signed(CLERK, true, 3);
    let late = world
        .settle_for(two, made.dispute_id, ("refused", "late_report"), 0)
        .await;
    assert!(late.is_ok(), "{late:?}");
}

// Verifies: SUP-095.
#[tokio::test]
async fn staff_are_alerted_at_half_and_near_the_end_of_each_time() {
    let world = World::place(xu(), &[(1, 90_000)]).await;
    let made = world.tricked(1, &[1]).await.unwrap();
    let begun = "UPDATE support.dispute SET opened_at = now() - interval '1 hour',
         due_at = now() + interval '40 hours'";
    world.set("dispute", begun);
    world.work().await;
    let codes = |world: &World| {
        let sent = "SELECT coalesce(string_agg(code, ',' ORDER BY id), '')
            FROM support.dispute_outbox WHERE code ~ '_(half|near)$'";
        world.number(sent)
    };
    assert_eq!(codes(&world), "");
    let moved = |to: &str| {
        format!(
            "UPDATE support.dispute SET opened_at = now() - interval '{to} hours',
             due_at = now() + interval '40 hours'"
        )
    };
    world.set("dispute", &moved("40"));
    world.work().await;
    world.work().await;
    assert_eq!(codes(&world), "decision_half");
    world.set("dispute", &moved("400"));
    world.work().await;
    assert_eq!(codes(&world), "decision_half,decision_near");
    world.stub.state().dispute.owner = None;
    world.paid(2, made.dispute_id, 80_000).await.unwrap();
    world.set(
        "dispute",
        "UPDATE support.dispute SET decided_at = now() - interval '47 hours',
         execution_due_at = now() + interval '1 hour'",
    );
    world.work().await;
    assert_eq!(codes(&world), "decision_half,decision_near,refund_near");
}

// Verifies: SUP-095.
#[tokio::test]
async fn the_watch_hears_of_a_passed_time_and_of_a_time_that_is_not_named() {
    let mut law = xu();
    law.refund_hours = None;
    let world = World::place(law, &[(1, 90_000)]).await;
    world.tricked(1, &[1]).await.unwrap();
    let ahead = "UPDATE support.dispute SET due_at = now() + interval '40 hours'";
    world.set("dispute", ahead);
    world.stub.state().alerts.clear();
    world.work().await;
    let heard = |world: &World| {
        let alerts = std::mem::take(&mut world.stub.state().alerts);
        let late = alerts.iter().any(|a| matches!(a, Alert::DeceptionLate(1)));
        let unnamed = |a: &Alert| matches!(a, Alert::DeceptionPeriodMissing(1));
        (late, alerts.iter().any(unnamed))
    };
    assert_eq!(heard(&world), (false, true));
    world.set(
        "dispute",
        "UPDATE support.dispute SET opened_at = now() - interval '2 hours',
         due_at = now() - interval '1 hour'",
    );
    world.work().await;
    assert_eq!(heard(&world), (true, true));
}

/// The next number of a simple generator with a fixed start: a failing run is repeated as is.
fn next(seed: &mut u64, below: i64) -> i64 {
    *seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    i64::try_from((*seed >> 33) % u64::try_from(below).unwrap()).unwrap()
}

// Verifies: SUP-096, SUP-097 (random payments, decisions, recalls and repeats).
#[tokio::test]
async fn no_loss_is_paid_twice_in_random_runs() {
    let mut seed = 20_261_229;
    let world = World::place(xu(), &[]).await;
    for run in 0_u8..24 {
        let mut law = xu();
        law.refund = next(&mut seed, 2) == 1;
        law.refund_max = Some(xaf(next(&mut seed, 60_000) + 1));
        law.excess_max = Some(xaf(next(&mut seed, 500)));
        law.receiver_share = u8::try_from(next(&mut seed, 101)).unwrap();
        let numbers = [run * 4 + 100, run * 4 + 101, run * 4 + 102];
        let amounts = [(); 3].map(|()| next(&mut seed, 30_000) + 1);
        {
            let mut state = world.stub.state();
            state.settings.disputes.tricked = law.clone();
            let sent = numbers.iter().zip(amounts);
            state.dispute.sent = sent.map(|(n, a)| (movement_number(*n), xaf(a))).collect();
            state.dispute.booked.clear();
        }
        let id = world.tricked(run + 1, &numbers).await.unwrap().dispute_id;
        let mut returned = 0;
        let mut left = amounts;
        for step in 0_u8..6 {
            let at = usize::try_from(next(&mut seed, 3)).unwrap();
            if left[at] > 0 && next(&mut seed, 2) == 1 {
                let part = next(&mut seed, left[at]) + 1;
                let reference = run * 8 + step;
                let mut first = movement_number(numbers[at]).to_bytes();
                first[14] = reference;
                let reference = MovementId::from_bytes(first).unwrap();
                for _ in 0..2 {
                    let mut ctx = world.context();
                    let payment = movement_number(numbers[at]);
                    let done = world
                        .module
                        .money_returned(&mut ctx, reference, payment, xaf(part));
                    done.await.unwrap();
                }
                left[at] -= part;
                returned += part;
            }
            world.work().await;
            if step == 2 {
                let bounds = format!(
                    "SELECT greatest(b.least_due, 1)::text || ' ' || b.most_due
                     FROM support.deception_bounds('{}') AS b",
                    uuid(id)
                );
                let bounds = world.number(&bounds);
                let (least, most) = bounds.split_once(' ').unwrap();
                let (least, most): (i64, i64) = (least.parse().unwrap(), most.parse().unwrap());
                if most >= least {
                    let paid = least + next(&mut seed, most - least + 1);
                    world.paid(run + 40, id, paid).await.unwrap();
                }
            }
        }
        holds(
            &world,
            id,
            &amounts,
            returned,
            i64::from(law.receiver_share),
        );
    }
}

fn uuid(id: DisputeId) -> String {
    format!("{:032x}", u128::from_be_bytes(id.to_bytes()))
}

/// What holds after every run, counted from what the owners of the money were told.
fn holds(world: &World, id: DisputeId, amounts: &[i64; 3], returned: i64, share: i64) {
    let state = world.stub.state();
    let loss: i64 = amounts.iter().sum();
    let of = |sql: &str| -> i64 { world.number(&sql.replace("$1", &uuid(id))).parse().unwrap() };
    let paid = of("SELECT coalesce(sum(amount), 0) FROM support.dispute_money
         WHERE dispute_id = '$1' AND state = 'done'");
    let own = |d: DisputeId| d == id;
    let against = state.dispute.against.iter().filter(|(k, _)| own(k.0));
    let against: i64 = against.map(|(_, c)| c.amount.minor_units()).sum();
    let customer = paid + returned - against;
    assert!(customer <= loss, "{customer} of {loss}");
    assert_eq!(
        against,
        (paid + returned - loss).max(0),
        "only what is above the loss"
    );
    let borne = paid - against;
    let claims = state.dispute.claims.iter().filter(|(k, _)| own(k.0));
    let claims: i64 = claims.map(|(_, c)| c.amount.minor_units()).sum();
    assert!(
        claims * 100 <= borne * share,
        "{claims} of {borne} at {share}%"
    );
    assert!(
        (borne * share - claims * 100) <= 300,
        "{claims} of {borne} at {share}%"
    );
    assert_eq!(mov(1), movement_number(mov(1).to_bytes()[15]));
}
