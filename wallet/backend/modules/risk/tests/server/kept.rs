// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! An amount kept at a receiver: every condition, a limited time, and freed once.

use std::sync::atomic::Ordering;

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Declared, Halt, UuidText};
use risk::{RiskApi, RiskError, op};

use crate::faults::PAYEE;
use crate::staff::{ANNA, BORIS, by, code, request};
use crate::world::{PARTY, World};

const MOVEMENT: &str = "mov_01m8qedc00e008000000000001";
const REPORT: &str = "frp_01m8qedc00e008000000000001";

fn trust<O: Declared>(key: u32) -> Admitted<O> {
    let ask = Ask::new(O::OPERATION, Caller::System).unwrap();
    let key = UuidText::parse(&format!("00000000-0000-4000-9000-{key:012}")).unwrap();
    Admitted::check(&ask.call().unwrap().with_key(key)).unwrap()
}

fn halted<T>(done: Result<T, Halt<RiskError>>) -> String {
    match done {
        Ok(_) => "done".to_owned(),
        Err(halt) => format!("{halt:?}"),
    }
}

impl World {
    /// The person paid the receiver 5,000 an hour ago, and both are known.
    async fn paid(&self) {
        let data = serde_json::json!({"movementId":MOVEMENT,"movementType":"transfer",
            "amount":{"currencyCode":"XAF","minorUnits":"5000"},
            "sourcePartyId":PARTY,"destinationPartyId":PAYEE});
        crate::upkeep::event(self, "movement.completed", "evt-paid", data).await;
        self.around.settings.lock().unwrap().keeping.on = true;
        *self.around.reporter.lock().unwrap() = Some(PARTY.to_owned());
        *self.around.receiver.lock().unwrap() = Some(PAYEE.to_owned());
    }

    async fn keep(&self, amount: i64) -> String {
        self.keep_with(1, amount).await
    }

    async fn keep_with(&self, key: u32, amount: i64) -> String {
        let call = trust::<op::KeepAmount>(key);
        let body = request::<op::KeepAmount>(serde_json::json!({"reportId":REPORT,
            "movementId":MOVEMENT,"walletId":"wal_01m8qedc00e008000000000001",
            "amount":{"currencyCode":"XAF","minorUnits":amount.to_string()},
            "confirmation":{"content":"eA==","evidence":"eQ=="}}));
        let mut ctx = self.context();
        let done: Result<_, Halt<RiskError>> = self.module.keep_amount(&mut ctx, &call, body).await;
        halted(done)
    }

    fn restriction(&self) -> String {
        self.db.ask("SELECT restriction FROM risk.kept")
    }

    async fn report_case(&self) {
        let opened = by::<op::OpenCase>(ANNA, None, 2);
        let body = request::<op::OpenCase>(serde_json::json!({
            "kind":"RISK_CASE_KIND_CUSTOMER_REPORT","subjectId":REPORT,"partyIds":[PARTY],
            "dueAt":"2099-01-01T00:00:00.000Z"}));
        let done = code(crate::staff::run!(self, open_case, opened, body));
        assert_eq!(done, "done");
    }

    fn body(&self, change: &str, hours: i64) -> serde_json::Value {
        let mut body = serde_json::json!({"restrictionId":self.restriction(),
            "change":format!("RISK_KEEP_CHANGE_{change}"),"reasonCode":"checked"});
        if hours > 0 {
            body["caseId"] = self.case_of("customer_report").0.into();
            let now = kit_ids::Clock::now(&kit_ids::SystemClock).unix_millis();
            let until = kit_ids::Instant::from_unix_millis(now + hours * 3_600_000).unwrap();
            body["endsAt"] = until.to_string().into();
        }
        body
    }

    async fn change(&self, call: Admitted<op::ReleaseAmount>, change: &str, hours: i64) -> String {
        self.send(call, self.body(change, hours)).await
    }

    async fn send(&self, call: Admitted<op::ReleaseAmount>, body: serde_json::Value) -> String {
        let body = request::<op::ReleaseAmount>(body);
        let mut ctx = self.context();
        let done: Result<_, Halt<RiskError>> =
            self.module.release_amount(&mut ctx, &call, body).await;
        halted(done)
    }

    fn calls(&self) -> Vec<String> {
        self.around.restrictions.lock().unwrap().clone()
    }
}

// Verifies: RSK-098. Example: RSK-098/a.
#[tokio::test]
async fn nothing_is_kept_unless_every_condition_holds() {
    let world = World::new(&[]).await;
    world.paid().await;
    world.around.settings.lock().unwrap().keeping.on = false;
    assert!(world.keep(5_000).await.contains("AMOUNT_NOT_KEPT"));
    world.around.settings.lock().unwrap().keeping.on = true;
    assert!(world.keep(5_001).await.contains("AMOUNT_NOT_KEPT"));
    // A shop, or an unknown holder, has no person behind the wallet.
    *world.around.receiver.lock().unwrap() = None;
    assert!(world.keep(5_000).await.contains("AMOUNT_NOT_KEPT"));
    *world.around.receiver.lock().unwrap() = Some(PAYEE.to_owned());
    world.tamper(
        "INSERT INTO risk.completed (movement, kind, source, destination, amount, completed_at,
             currency)
         SELECT 'mov_before', kind, source, destination, amount, completed_at - interval '1 day',
             currency FROM risk.completed",
    );
    assert!(world.keep(5_000).await.contains("AMOUNT_NOT_KEPT"));
    assert_eq!(world.calls(), Vec::<String>::new());
    let more = format!(
        "INSERT INTO risk.kept (movement, restriction, report, reporter, wallet, amount, currency,
            ends_at) VALUES ('{MOVEMENT}', gen_random_uuid(), 'r', '{PARTY}', 'w', 5001, 'XAF',
            now() + interval '1 hour')"
    );
    world.denied(&more, "WC003", "no more is kept than was paid");
    let long = more.replace("5001", "5000").replace("1 hour", "73 hours");
    world.denied(&long, "WC003", "an amount is kept for a limited time");
}

// Verifies: RSK-098, RSK-099. Example: RSK-098/a.
#[tokio::test]
async fn an_amount_is_prolonged_by_two_and_freed_once() {
    let world = World::new(&[]).await;
    world.paid().await;
    assert_eq!(world.keep(4_000).await, "done");
    assert_eq!(world.keep(4_000).await, "done");
    assert_eq!(world.calls(), vec!["restrict 4000"]);
    world.report_case().await;
    let longer = "UPDATE risk.kept SET ends_at = ends_at + interval '1 hour'";
    world.denied(longer, "WC003", "two persons prolong it with a case");
    let link =
        format!("INSERT INTO risk.staff_link (staff, own_party) VALUES ('{ANNA}', '{PAYEE}')");
    world.tamper(&link);
    let own = by::<op::ReleaseAmount>(ANNA, Some(BORIS), 3);
    let refused = world.change(own, "PROLONG", 48).await;
    assert!(refused.contains("CONFLICT_OF_INTEREST"), "{refused}");
    world.tamper("UPDATE risk.staff_link SET own_party = 'pty_other'");
    // Another case than the one of this report opens nothing.
    let other = by::<op::ReleaseAmount>(ANNA, Some(BORIS), 8);
    world.tamper("UPDATE risk.case_file SET subject = 'frp_other'");
    assert_ne!(world.change(other, "PROLONG", 48).await, "done");
    world.tamper(&format!("UPDATE risk.case_file SET subject = '{REPORT}'"));
    let two = by::<op::ReleaseAmount>(ANNA, Some(BORIS), 4);
    assert_eq!(world.change(two, "PROLONG", 48).await, "done");
    let endless = by::<op::ReleaseAmount>(ANNA, Some(BORIS), 5);
    assert_ne!(world.change(endless, "PROLONG", 100).await, "done");
    assert_eq!(world.change(trust(6), "FREE", 0).await, "done");
    assert_eq!(world.change(trust(7), "FREE", 0).await, "done");
    assert_eq!(
        world.calls(),
        vec!["restrict 4000", "restrict 4000", "free"]
    );
    let back = "UPDATE risk.kept SET state = 'kept', free_due = false";
    world.denied(back, "WC003", "a freed amount stays free");
    // The first key still gets its first answer; a new intention is refused.
    assert_eq!(world.keep(4_000).await, "done");
    assert!(world.keep_with(9, 4_000).await.contains("AMOUNT_NOT_KEPT"));
    assert_eq!(world.calls().len(), 3);
}

// Verifies: RSK-098, RSK-099.
#[tokio::test]
async fn a_key_carries_one_content_also_before_its_answer() {
    let world = World::new(&[]).await;
    world.paid().await;
    // The other part gives no answer: the first call has no answer yet, but has its key.
    world.around.mute.store(true, Ordering::SeqCst);
    assert_ne!(world.keep_with(1, 4_000).await, "done");
    world.around.mute.store(false, Ordering::SeqCst);
    let other = world.keep_with(1, 3_000).await;
    assert!(other.contains("KEY_REUSED"), "{other}");
    assert_eq!(world.keep_with(1, 4_000).await, "done");
    world.report_case().await;
    let two = || by::<op::ReleaseAmount>(ANNA, Some(BORIS), 3);
    world.around.mute.store(true, Ordering::SeqCst);
    assert_ne!(world.change(two(), "PROLONG", 24).await, "done");
    world.around.mute.store(false, Ordering::SeqCst);
    let mut free = world.body("FREE", 0);
    free["caseId"] = world.case_of("customer_report").0.into();
    let freed = world.send(two(), free).await;
    assert!(freed.contains("KEY_REUSED"), "{freed}");
    assert_eq!(world.db.ask("SELECT state FROM risk.kept"), "kept");
    world.denied(
        "INSERT INTO risk.started (caller, operation, key, content)
         VALUES ('c', 'o', gen_random_uuid(), sha256('x'))",
        "42501",
        "permission denied",
    );
}

/// What the module's own role would write to prolong by hand.
fn prolongation(case: &str, first: &str, second: &str) -> String {
    format!(
        "INSERT INTO risk.prolongation (movement, ends_at, case_id, reason, first_staff,
             second_staff)
         SELECT movement, ends_at + interval '1 hour', '{case}', 'r', '{first}', '{second}'
         FROM risk.kept"
    )
}

// Verifies: RSK-099.
#[tokio::test]
async fn every_prolongation_is_a_row_of_two_persons_not_concerned() {
    let world = World::new(&[]).await;
    world.paid().await;
    assert_eq!(world.keep(5_000).await, "done");
    world.report_case().await;
    let case = world.db.ask("SELECT id FROM risk.case_file");
    let two = by::<op::ReleaseAmount>(ANNA, Some(BORIS), 3);
    assert_eq!(world.change(two, "PROLONG", 24).await, "done");
    // The names of the first one do not carry a second one.
    let longer = "UPDATE risk.kept SET ends_at = ends_at + interval '1 hour'";
    world.denied(longer, "WC003", "two persons prolong it with a case");
    // Nor does the row of an earlier transaction bring the end back.
    let end = world.db.ask("SELECT ends_at FROM risk.kept");
    world.allowed("UPDATE risk.kept SET ends_at = ends_at - interval '1 hour'");
    let back = format!("UPDATE risk.kept SET ends_at = '{end}'");
    world.denied(&back, "WC003", "two persons prolong it with a case");
    world.denied(
        &prolongation(&case, ANNA, ANNA),
        "23514",
        "prolongation_two",
    );
    for (who, party) in [(ANNA, PARTY), (BORIS, PAYEE)] {
        world.tamper(&format!(
            "INSERT INTO risk.staff_link (staff, own_party) VALUES ('{who}', '{party}')"
        ));
        let concerned = prolongation(&case, ANNA, BORIS);
        world.denied(&concerned, "WC003", "a person concerned does not prolong");
        world.tamper("UPDATE risk.staff_link SET own_party = 'pty_none'");
    }
    let wrong = "only the case of this report prolongs";
    for change in [
        "subject = 'frp_other'",
        "kind = 'fraud'",
        "state = 'decided', result = 'not_confirmed', decided_by = 'stf_1'",
    ] {
        world.tamper(&format!("UPDATE risk.case_file SET {change}"));
        world.denied(&prolongation(&case, ANNA, BORIS), "WC003", wrong);
        world.tamper(&format!(
            "UPDATE risk.case_file SET subject = '{REPORT}', kind = 'customer_report',
             state = 'open', result = NULL, decided_by = NULL"
        ));
    }
    let history = "UPDATE risk.prolongation SET reason = 'other'";
    world.denied(history, "42501", "permission denied");
    world.denied(
        "DELETE FROM risk.prolongation",
        "42501",
        "permission denied",
    );
    let rows = "SELECT count(*) FROM risk.prolongation";
    assert_eq!(world.db.ask(rows), "1");
    let again = by::<op::ReleaseAmount>(ANNA, Some(BORIS), 4);
    assert_eq!(world.change(again, "PROLONG", 48).await, "done");
    assert_eq!(world.db.ask(rows), "2");
}

// Verifies: RSK-099.
#[tokio::test]
async fn an_amount_is_never_kept_after_its_end() {
    let world = World::new(&[]).await;
    world.paid().await;
    assert_eq!(world.keep(5_000).await, "done");
    world.report_case().await;
    let case = world.db.ask("SELECT id FROM risk.case_file");
    world.tamper("UPDATE risk.kept SET state = 'placing'");
    let kept = "UPDATE risk.kept SET state = 'kept'";
    world.allowed(kept);
    world.tamper("UPDATE risk.kept SET state = 'placing', ends_at = now() - interval '1 second'");
    world.denied(kept, "WC003", "an amount is not kept after its end");
    world.tamper("UPDATE risk.kept SET state = 'kept'");
    let late = prolongation(&case, ANNA, BORIS);
    world.denied(
        &late,
        "WC003",
        "only a kept amount is prolonged, before its end",
    );
}

// Verifies: RSK-099.
#[tokio::test(flavor = "multi_thread")]
async fn two_calls_at_once_prolong_once_each() {
    let world = World::new(&[]).await;
    world.paid().await;
    assert_eq!(world.keep(5_000).await, "done");
    world.report_case().await;
    let body = world.body("PROLONG", 24);
    let first = by::<op::ReleaseAmount>(ANNA, Some(BORIS), 3);
    let second = by::<op::ReleaseAmount>(ANNA, Some(BORIS), 4);
    let (one, two) = tokio::join!(
        world.send(first, body.clone()),
        world.send(second, body.clone())
    );
    assert_eq!((one.as_str(), two.as_str()), ("done", "done"));
    let rows = "SELECT count(*) FROM risk.prolongation";
    assert_eq!(world.db.ask(rows), "1");
}

// Verifies: RSK-098.
#[tokio::test(flavor = "multi_thread")]
async fn two_calls_at_once_keep_the_amount_and_free_nothing() {
    let world = World::new(&[]).await;
    world.paid().await;
    let (one, two) = tokio::join!(world.keep_with(1, 5_000), world.keep_with(2, 5_000));
    assert_eq!((one.as_str(), two.as_str()), ("done", "done"));
    assert_eq!(world.db.ask("SELECT state FROM risk.kept"), "kept");
    assert!(!world.calls().contains(&"free".to_owned()));
}

// Verifies: RSK-099.
#[tokio::test]
async fn an_amount_is_freed_at_its_end_and_when_the_report_is_not_confirmed() {
    let world = World::new(&[]).await;
    world.paid().await;
    assert_eq!(world.keep(5_000).await, "done");
    world.tamper("UPDATE risk.kept SET ends_at = now() - interval '1 second'");
    let late = by::<op::ReleaseAmount>(ANNA, Some(BORIS), 2);
    world.report_case().await;
    assert!(
        world
            .change(late, "PROLONG", 1)
            .await
            .contains("AMOUNT_NOT_KEPT")
    );
    world.upkeep().await;
    world.upkeep().await;
    assert_eq!(world.calls(), vec!["restrict 5000", "free"]);
    let state = "SELECT state FROM risk.kept";
    assert_eq!(world.db.ask(state), "free");
    // The end of the case frees what is still kept.
    world.tamper(
        "UPDATE risk.kept SET state = 'kept', free_due = false,
        ends_at = now() + interval '1 hour'",
    );
    assert_eq!(world.claim(4, "customer_report", ANNA).await, "done");
    let none = serde_json::json!({});
    let step = ("DECIDE", "NOT_CONFIRMED");
    let done = world.decide_on(5, "customer_report", (ANNA, None), step, none);
    assert_eq!(done.await, "done");
    let due = "SELECT free_due::text FROM risk.kept";
    assert_eq!(world.db.ask(due), "true");
    world.upkeep().await;
    assert_eq!(world.db.ask(state), "free");
}
