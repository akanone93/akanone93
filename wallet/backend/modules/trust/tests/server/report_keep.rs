// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The amount kept at a receiver, the decision and the end of a report.

#![allow(
    clippy::arithmetic_side_effects,
    reason = "a test counts times around the clock of the database"
)]

use core::sync::atomic::Ordering;
use core::time::Duration;

use kit_contract::UuidText;
use kit_ids::{CaseId, FraudReportId, Instant};
use kit_money::{Currency, Money};
use trust::{
    AddToReportRequest, KeepRules, PaymentFacts, Receiver, ReportDone, TrustApi, TrustReport,
    TrustReportKind, TrustReportResult, TrustReportState, op,
};

use crate::database::assert_refused;
use crate::report::{THIRD, inside, outside, payment, request};
use crate::world::{OTHER, OWNER, PERSON, World, halt, hex, key, person};

const RULES: KeepRules = KeepRules {
    window: Duration::from_hours(24),
    time: Duration::from_hours(24),
    per_reporter: 2,
};

/// A first payment to a person, completed a while ago.
pub(crate) fn fresh(world: &World) -> PaymentFacts {
    let millis: i64 = world
        .ask("SELECT (extract(epoch FROM now()) * 1000)::bigint")
        .parse()
        .unwrap();
    let ago = Instant::from_unix_millis(millis - 2_400_000).unwrap();
    let mut facts = payment(PERSON, inside(OTHER));
    facts.made_at = ago;
    facts.completed_at = Some(ago);
    world
        .stub
        .day_from_now
        .store(millis + 86_000_000, Ordering::SeqCst);
    facts
}

pub(crate) async fn keeping() -> World {
    let world = World::new().await;
    let settings = world.stub.state().reports.settings.as_mut().map(|s| {
        s.keep = Some(RULES);
    });
    settings.unwrap();
    world
}

impl World {
    /// A report that asks to keep, confirmed with `approve`.
    pub(crate) async fn keeps(
        &self,
        approval: u32,
        numbers: &[u32],
    ) -> Result<TrustReport, String> {
        let admitted = person::<op::ReportFraud>(OWNER.approving(approval), key())?;
        let mut asked = request(TrustReportKind::Tricked, numbers);
        asked.keep_amount = true;
        let mut ctx = self.context();
        let done = self.module.report_fraud(&mut ctx, &admitted, asked).await;
        done.map(|a| a.report).map_err(halt)
    }

    pub(crate) async fn decide(&self, report: FraudReportId, result: TrustReportResult) {
        let case = self.ask(&format!(
            "SELECT case_id FROM trust.fraud_report WHERE id = '{}'",
            hex(&report.to_bytes())
        ));
        let case = case.replace('-', "");
        let case = u128::from_str_radix(&case, 16).unwrap().to_be_bytes();
        let case = CaseId::from_bytes(case).unwrap();
        let mut ctx = self.context();
        let done = self.module.case_closed(&mut ctx, report, case, result);
        done.await.unwrap();
    }

    fn kept(&self) -> String {
        self.ask(
            "SELECT coalesce(string_agg(state || ':' || coalesce(amount::text, '-'), ' '
                 ORDER BY asked_at, movement_id), '') FROM trust.kept_amount",
        )
    }

    async fn sweep(&self) {
        let mut ctx = self.context();
        self.module.resume(&mut ctx).await.unwrap();
    }
}

// Verifies: TRS-056, TRS-057.
// Example: TRS-056/a.
#[tokio::test(flavor = "multi_thread")]
async fn what_is_left_of_a_first_payment_to_a_person_is_kept_and_the_receiver_told() {
    let world = keeping().await;
    world.pays(1, fresh(&world));
    // `risk` keeps what is there, which is less than was paid.
    let etb = Currency::parse("ETB").unwrap();
    let ends = world.stub.day_from_now.load(Ordering::SeqCst);
    world.stub.state().reports.kept = Some(ReportDone::Kept {
        restriction: UuidText::parse("00000000-0000-4000-8000-000000000071").unwrap(),
        amount: Money::new(etb, 120_000),
        ends_at: Instant::from_unix_millis(ends).unwrap(),
    });
    let report = world.keeps(1, &[1]).await.unwrap();
    assert_eq!(world.kept(), "kept:120000");
    let asked = world.acted("keep");
    let ask = asked[0].keep.as_ref().unwrap();
    assert_eq!(asked[0].amount.unwrap().minor_units(), 300_000);
    assert!(ask.request.contains("keepAmount"));
    let told = world.ask(
        "SELECT string_agg(o::text, ' ') FROM trust.kit_outbox AS o WHERE kind LIKE '%amountKept%'",
    );
    assert!(told.contains("120000"), "{told}");
    assert!(
        !told.contains(PERSON) && !told.contains(&hex(&crate::world::party(PERSON).to_bytes()))
    );
    // Before its end nobody of this module frees it.
    world.steps_due();
    world.sweep().await;
    assert_eq!(world.kept(), "kept:120000");
    assert_eq!(world.acted("release").len(), 0);
    // The time is over; while `risk` still holds it, the row stays.
    world.force(
        "kept_amount",
        "UPDATE trust.kept_amount SET ends_at = now() - interval '1 s',
             check_at = now() - interval '1 s'",
    );
    world.stub.state().reports.silent.insert("release");
    world.sweep().await;
    assert_eq!(world.kept(), "kept:120000");
    world.stub.state().reports.silent.clear();
    world.steps_due();
    world.sweep().await;
    assert_eq!(world.kept(), "released:120000");
    let last = world.acted("release").pop().unwrap();
    assert_eq!(last.action, trust::ReportAction::KeptEnded);
    assert!(world.events().contains("trust.amountReleased"));
    assert_eq!(report.state, TrustReportState::Open);
}

// Verifies: TRS-056.
// Example: TRS-056/b.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_is_kept_unless_every_condition_holds() {
    let world = keeping().await;
    let base = fresh(&world);
    let receiver = |person, first| {
        let mut facts = base.clone();
        if let Some(Receiver::Inside {
            person: p,
            first: f,
            ..
        }) = &mut facts.receiver
        {
            (*p, *f) = (person, first);
        }
        facts
    };
    let mut pending = base.clone();
    pending.completed_at = None;
    let mut old = base.clone();
    old.completed_at = Some(crate::world::at("2026-01-05T10:00:01.000Z"));
    let mut away = base.clone();
    away.receiver = Some(outside());
    let cases = [
        receiver(false, true),
        receiver(true, false),
        pending,
        old,
        away,
    ];
    for (number, facts) in (1..).zip(cases) {
        world.pays(number, facts);
        world.keeps(number, &[number]).await.unwrap();
    }
    assert_eq!(world.kept(), "");
    assert_eq!(world.acted("keep").len(), 0);
    // Without `approve` the request is refused; with keeping off nothing is kept.
    world.pays(8, base.clone());
    let admitted = person::<op::ReportFraud>(OWNER, key()).unwrap();
    let mut asked = request(TrustReportKind::Tricked, &[8]);
    asked.keep_amount = true;
    let mut ctx = world.context();
    let done = world.module.report_fraud(&mut ctx, &admitted, asked).await;
    assert_eq!(done.map_err(halt).unwrap_err(), "WLT-0012");
    world.stub.state().confirms_change = Some(false);
    assert_eq!(world.keeps(8, &[8]).await.unwrap_err(), "WLT-0012");
    world.stub.state().confirms_change = None;
    world.keeps(9, &[8]).await.unwrap();
    world.stub.state().confirms_change = Some(true);
    world.stub.state().reports.settings = None;
    world.pays(10, base);
    world.keeps(10, &[10]).await.unwrap();
    assert_eq!(world.kept(), "");
}

// Verifies: TRS-056.
#[tokio::test(flavor = "multi_thread")]
async fn one_person_keeps_no_more_than_the_limit_also_at_one_moment() {
    let world = keeping().await;
    for number in 1..=5 {
        world.pays(number, fresh(&world));
    }
    world.keeps(1, &[1]).await.unwrap();
    world.keeps(2, &[2]).await.unwrap();
    // Two others are allowed beside the third; the fourth has three.
    let (a, b) = tokio::join!(world.keeps(3, &[3]), world.keeps(4, &[4, 5]));
    a.unwrap();
    b.unwrap();
    assert_eq!(world.count("kept_amount"), "3");
}

// Verifies: TRS-058.
// Example: TRS-058/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_false_report_frees_at_once_and_two_of_them_keep_nothing_any_more() {
    let world = keeping().await;
    for number in 1..=3 {
        world.pays(number, fresh(&world));
    }
    for number in 1..=2 {
        let report = world.keeps(number, &[number]).await.unwrap();
        world
            .decide(report.report_id, TrustReportResult::FalseReport)
            .await;
    }
    assert_eq!(world.kept(), "released:300000 released:300000");
    assert_eq!(world.acted("release").len(), 2);
    let free = world.acted("release")[0].action;
    assert_eq!(free, trust::ReportAction::Release);
    let third = world.keeps(3, &[3]).await.unwrap();
    assert_eq!(third.state, TrustReportState::Open);
    assert_eq!(world.count("kept_amount"), "2");
    assert_eq!(world.acted("case").len(), 3);
}

// Verifies: TRS-056, TRS-058.
#[tokio::test(flavor = "multi_thread")]
async fn risk_is_not_believed_beyond_the_payment_the_time_or_the_report() {
    let world = keeping().await;
    let etb = Currency::parse("ETB").unwrap();
    let day = |world: &World| world.stub.day_from_now.load(Ordering::SeqCst);
    let answer = |amount, ends| {
        Some(ReportDone::Kept {
            restriction: UuidText::parse("00000000-0000-4000-8000-000000000071").unwrap(),
            amount: Money::new(etb, amount),
            ends_at: Instant::from_unix_millis(ends).unwrap(),
        })
    };
    world.pays(1, fresh(&world));
    world.stub.state().reports.kept = answer(300_001, day(&world));
    world.keeps(1, &[1]).await.unwrap();
    world.pays(2, fresh(&world));
    world.stub.state().reports.kept = answer(10, day(&world) + 3_600_000);
    world.keeps(2, &[2]).await.unwrap();
    assert_eq!(world.kept(), "asked:- asked:-");
    // What was not taken is freed again.
    world.sweep().await;
    assert_eq!(world.kept(), "released:- released:-");
    assert!(!world.events().contains("trust.amount"));
}

// Verifies: TRS-058.
#[tokio::test(flavor = "multi_thread")]
async fn a_withdrawal_gives_up_a_kept_amount_only_with_a_confirmation() {
    let world = keeping().await;
    world.pays(1, fresh(&world));
    let report = world.keeps(1, &[1]).await.unwrap();
    let plain = world.take_back(OWNER, report.report_id).await;
    assert_eq!(plain.unwrap_err(), "WLT-0012");
    assert_eq!(world.kept(), "kept:300000");
    world
        .take_back(OWNER.approving(2), report.report_id)
        .await
        .unwrap();
    assert_eq!(world.kept(), "released:300000");
}

// Verifies: TRS-061.
#[tokio::test(flavor = "multi_thread")]
async fn a_decision_is_taken_once_from_the_case_of_the_report_and_then_it_closes() {
    let world = keeping().await;
    world.pays(1, fresh(&world));
    let report = world.keeps(1, &[1]).await.unwrap();
    let id = report.report_id;
    let other = CaseId::parse("cas_01m8qedc00e008000000000009").unwrap();
    let mut ctx = world.context();
    let confirmed = TrustReportResult::Confirmed;
    let done = world.module.case_closed(&mut ctx, id, other, confirmed);
    done.await.unwrap();
    assert_eq!(world.count("report_decision"), "0");
    world.decide(id, confirmed).await;
    world.decide(id, TrustReportResult::FalseReport).await;
    let read = world.read(OWNER, id).await.unwrap();
    assert_eq!(read.state, TrustReportState::Decided);
    assert_eq!(read.result, Some(confirmed));
    assert_eq!(world.acted("payee_block").len(), 1);
    let decided =
        world.ask("SELECT count(*) FROM trust.kit_outbox WHERE kind LIKE '%fraudReportDecided%'");
    assert_eq!(decided, "1");
    // Confirmed: the amount stays until its end, and the report stays with it.
    world.sweep().await;
    assert_eq!(world.kept(), "kept:300000");
    assert_eq!(world.count("fraud_report WHERE state = 'closed'"), "0");
    world.force(
        "kept_amount",
        "UPDATE trust.kept_amount SET ends_at = now() - interval '1 s',
             check_at = now() - interval '1 s'",
    );
    world.force(
        "fraud_report",
        "UPDATE trust.fraud_report SET close_check_at = now()",
    );
    world.stub.state().reports.ended = None;
    world.sweep().await;
    assert_eq!(world.kept(), "released:300000");
    assert_eq!(world.count("fraud_report WHERE state = 'closed'"), "0");
    world.stub.state().reports.ended = Some(true);
    world.force(
        "fraud_report",
        "UPDATE trust.fraud_report SET close_check_at = now()",
    );
    world.sweep().await;
    assert_eq!(world.count("fraud_report WHERE state = 'closed'"), "1");
}

// Verifies: TRS-056, TRS-058.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_keeps_an_amount_only_under_every_condition() {
    let world = keeping().await;
    world.pays(1, fresh(&world));
    world.pays(2, payment(PERSON, inside(THIRD)));
    let report = world.keeps(1, &[1, 2]).await.unwrap();
    let id = hex(&report.report_id.to_bytes());
    assert_eq!(world.count("kept_amount"), "1");
    let second = format!(
        "INSERT INTO trust.kept_amount (movement_id, report_id, approval_id, content, request,
             session_id, keep_window, keep_time, per_reporter, receiver_id, wallet_id, check_at)
         SELECT movement_id, report_id, gen_random_uuid(), 'c', 'r', gen_random_uuid(), 86400,
             86400, 2, payee_id, wallet_id, now() FROM trust.report_payment
         WHERE report_id = '{id}' AND NOT EXISTS (SELECT 1 FROM trust.kept_amount AS k
             WHERE k.movement_id = report_payment.movement_id)"
    );
    assert_refused(&world, &second, "WC003", "condition of keeping");
    for (change, text) in [
        ("amount = 300001", "does not change"),
        ("ends_at = ends_at + interval '1 h'", "does not change"),
        ("state = 'released'", "ends at its time"),
        ("state = 'asked', amount = NULL", "does not change"),
    ] {
        let statement = format!("UPDATE trust.kept_amount SET {change}");
        assert_refused(&world, &statement, "WC003", text);
    }
    world.force(
        "kept_amount",
        "UPDATE trust.kept_amount SET state = 'asked', amount = NULL, currency = NULL,
             restriction_id = NULL, ends_at = NULL",
    );
    for (amount, hours) in [(300_001, 1), (10, 25)] {
        let statement = format!(
            "UPDATE trust.kept_amount SET state = 'kept', amount = {amount}, currency = 'ETB',
                 restriction_id = gen_random_uuid(), ends_at = now() + interval '{hours} h'"
        );
        assert_refused(&world, &statement, "WC003", "no more than the payment");
    }
    let close = format!(
        "UPDATE trust.fraud_report SET state = 'closed', result = 'confirmed',
             decided_at = now() WHERE id = '{id}'"
    );
    assert_refused(&world, &close, "WC003", "money of the report has no end");
}

// Verifies: TRS-056.
#[tokio::test(flavor = "multi_thread")]
async fn keeping_can_be_asked_later_and_an_unanswered_one_ends_at_its_time() {
    let world = keeping().await;
    world.pays(1, fresh(&world));
    let report = world.report(OWNER, request(TrustReportKind::Tricked, &[1]));
    let id = report.await.unwrap().report_id;
    world.stub.state().reports.silent.insert("keep");
    let admitted = person::<op::AddToReport>(OWNER.approving(3), key()).unwrap();
    for _ in 0..2 {
        let asked = AddToReportRequest {
            report_id: id,
            movement_ids: Vec::new(),
            answers: Vec::new(),
            note: None,
            keep_amount: true,
        };
        let mut ctx = world.context();
        let done = world.module.add_to_report(&mut ctx, &admitted, asked).await;
        done.map_err(halt).unwrap();
    }
    assert_eq!(world.kept(), "asked:-");
    world.force(
        "kept_amount",
        "UPDATE trust.kept_amount SET check_at = now() - interval '1 s'",
    );
    world.sweep().await;
    assert_eq!(world.kept(), "released:-");
    assert_eq!(
        world.ask("SELECT state FROM trust.report_step WHERE step = 'keep'"),
        "not_possible"
    );
}
