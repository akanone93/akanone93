// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Runs over completed movements, their alerts, and what follows a suspicion.

use kit_contract::{Caller, Value};
use kit_ids::{Instant, SystemClock};
use risk::{Incoming, RiskApi, RiskOutcome, op};

use crate::faults::PAYEE;
use crate::staff::{ANNA, BORIS, CARA, by, code, request, run};
use crate::world::{PARTY, World, admitted, payment, rule};

pub(crate) fn watch(id: &str) -> String {
    let when = r#"{"field":"in_sum@24h","operator":"at_least","value":1000}"#;
    rule(id, when, r#""alert":"aml""#, 10).replace(r#""runs":"before""#, r#""runs":"hourly""#)
}

impl World {
    /// A movement of 5,000 to this party that was completed so many hours ago.
    pub(crate) async fn arrived(&self, movement: u32, to: &str, hours: i64) {
        let at = kit_ids::Clock::now(&SystemClock).unix_millis() - hours * 3_600_000;
        let at = Instant::from_unix_millis(at).unwrap();
        let id = format!("mov_01m8qedc00e0080000000{movement:05}");
        let data = serde_json::json!({"movementId":id,"movementType":"transfer",
            "amount":{"currencyCode":"XAF","minorUnits":"5000"},"destinationPartyId":to});
        let event_id = format!("evt-{movement}");
        let (module, data, event_id) = (&self.module, &data, &event_id);
        let mut ctx = self.context();
        ctx.transaction_boxed(kit_db::Cause::operation("risk.Observe"), |tx| {
            Box::pin(async move {
                let kind = "movement.completed";
                let event = Incoming {
                    kind,
                    id: event_id,
                    at,
                    data,
                };
                module.take_event(tx, event).await.unwrap();
                Ok::<_, kit_db::DbError>(())
            })
        })
        .await
        .unwrap();
        self.tamper(&format!(
            "UPDATE risk.completed SET noted_at = now() - interval '{hours} hours'
             WHERE movement = '{id}'"
        ));
    }

    pub(crate) async fn upkeep(&self) {
        let mut ctx = self.context();
        self.module.keep_up(&mut ctx).await.unwrap();
    }

    fn counts(&self) -> String {
        self.db.ask(
            "SELECT (SELECT count(*) FROM risk.alert) || ' ' ||
             (SELECT count(*) FROM risk.case_file WHERE kind = 'aml')",
        )
    }

    /// An alert, its case claimed by Anna and decided as a suspicion by two persons.
    pub(crate) async fn suspicion(&self, way: &str) {
        self.arrived(1, PARTY, 3).await;
        self.upkeep().await;
        assert_eq!(self.claim(1, "aml", ANNA).await, "done");
        let more = serde_json::json!({"noteRef":"nte_01m8qedc00e008000000000001",
            "evidence":["mov_1"],"suspicionWay":format!("RISK_SUSPICION_WAY_{way}")});
        let step = ("DECIDE", "SUSPICION");
        let one = self
            .decide_on(2, "aml", (ANNA, None), step, more.clone())
            .await;
        assert_ne!(one, "done");
        let two = self
            .decide_on(3, "aml", (ANNA, Some(BORIS)), step, more)
            .await;
        assert_eq!(two, "done");
    }

    async fn approve(&self, key: u32, who: &str, agree: bool) -> String {
        let id = self.db.ask("SELECT id FROM risk.suspicion_report");
        let call = by::<op::ApproveSuspicionReport>(who, Some(BORIS), key);
        let body: Value = serde_json::json!({"reportId":id,"agree":agree,"reasonCode":"seen"});
        let body = request::<op::ApproveSuspicionReport>(body);
        code(run!(self, approve_suspicion_report, call, body))
    }
}

// Verifies: RSK-080, RSK-081. Example: RSK-080/a.
#[tokio::test]
async fn a_stopped_run_is_repeated_and_nothing_is_there_twice() {
    let world = World::new(&[watch("mule")]).await;
    world.arrived(1, PARTY, 3).await;
    world.tamper(
        "CREATE FUNCTION risk.stop() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER AS
         $$ BEGIN PERFORM pg_terminate_backend(pg_backend_pid()); RETURN NEW; END $$;
         CREATE TRIGGER stop AFTER INSERT ON risk.alert FOR EACH ROW EXECUTE FUNCTION risk.stop()",
    );
    let mut ctx = world.context();
    assert!(world.module.keep_up(&mut ctx).await.is_err());
    assert_eq!(world.counts(), "0 0");
    let claimed = "SELECT count(*) FROM risk.completed WHERE hourly_at IS NOT NULL";
    assert_eq!(world.db.ask(claimed), "0");
    world.tamper("DROP TRIGGER stop ON risk.alert");
    world.upkeep().await;
    world.upkeep().await;
    assert_eq!(world.counts(), "1 1");
    assert_eq!(world.db.ask(claimed), "1");
    // A later period adds its alert to the open case.
    world.arrived(2, PARTY, 2).await;
    world.upkeep().await;
    assert_eq!(world.counts(), "2 1");
}

// Verifies: RSK-113.
#[tokio::test]
async fn an_alert_has_its_time_by_severity_rises_after_it_and_only_persons_close_it() {
    let world = World::new(&[watch("mule")]).await;
    world.around.settings.lock().unwrap().cases.alert = Some([3_600, 7_200, 36_000]);
    let left = "SELECT round(extract(epoch FROM due_at - now()) / 600) FROM risk.case_file
        WHERE kind = 'aml' ORDER BY at DESC LIMIT 1";
    // A person whose rating nobody knows counts as high.
    world.arrived(1, PARTY, 3).await;
    world.upkeep().await;
    assert_eq!(world.db.ask(left), "6");
    let low = "INSERT INTO risk.rating (party, rating, state, points, set_by, review_at,
        cause_id) VALUES ('PARTY', 'low', 'current', 10, 'calculation', '2099-01-01',
        kit.current_cause())";
    world.tamper(&low.replace("PARTY", PAYEE));
    world.arrived(2, PAYEE, 3).await;
    world.upkeep().await;
    assert_eq!(world.db.ask(left), "12");
    // A later alert of a person who has become a high risk shortens the open case.
    world.tamper("UPDATE risk.rating SET rating = 'high'");
    world.arrived(3, PAYEE, 2).await;
    world.upkeep().await;
    assert_eq!(world.db.ask(left), "6");
    // Nobody makes it longer, and nobody makes that of another kind shorter.
    let longer = "UPDATE risk.case_file SET due_at = due_at + interval '1 minute'";
    world.denied(longer, "WC003", "a deadline is not moved");
    let shorter = "UPDATE risk.case_file SET due_at = due_at - interval '1 minute'";
    world.tamper(
        "UPDATE risk.case_file SET kind = 'rating' WHERE party = 'OTHER'"
            .replace("OTHER", PARTY)
            .as_str(),
    );
    world.denied(shorter, "WC003", "a deadline is not moved");
    world.tamper("UPDATE risk.case_file SET kind = 'aml'");
    // When the time has passed the team leader has it, and it stays open.
    let raised = "SELECT count(*) FROM risk.case_file WHERE kind = 'aml' AND state = 'open'
        AND raised_at IS NOT NULL";
    assert_eq!(world.db.ask(raised), "0");
    world.tamper("UPDATE risk.case_file SET due_at = now() - interval '9 days'");
    world.upkeep().await;
    world.upkeep().await;
    assert_eq!(world.db.ask(raised), "2");
    // The program cannot close it, whatever it says.
    let own = "UPDATE risk.case_file SET state = 'decided', result = 'no_suspicion',
        decided_by = 'system', note_ref = 'nte_1', evidence = '{mov_1}'";
    world.denied(own, "WC003", "decide only what they may");
}

// Verifies: RSK-082, RSK-083, RSK-086. Example: RSK-084/a.
#[tokio::test]
async fn a_report_is_prepared_approved_by_another_and_no_module_reads_it() {
    let world = World::new(&[watch("mule")]).await;
    world.suspicion("GO_ON").await;
    let report = "SELECT state || ' ' || array_to_string(grounds, ',') || ' ' ||
        cardinality(movements) FROM risk.suspicion_report";
    assert_eq!(world.db.ask(report), "prepared mule 1");
    // Going on stops nothing.
    let paid = world.outcome(5, &payment(5, 100, PAYEE)).await;
    assert_eq!(paid, RiskOutcome::Allow);
    let id = world.db.ask("SELECT id FROM risk.suspicion_report");
    let call = admitted::<op::GetSuspicionReport>(Caller::System, 6, &[]);
    let body = request::<op::GetSuspicionReport>(serde_json::json!({"reportId":id,
        "reportingId":"rpt_01m8qedc00e008000000000001"}));
    let module = code(run!(world, get_suspicion_report, call, body));
    assert!(module.contains("NOT_ALLOWED"), "{module}");
    // At once, since no deadline can be read; told once.
    world.upkeep().await;
    world.upkeep().await;
    assert_eq!(*world.around.alerted.lock().unwrap(), vec![true]);
    let own = world.approve(7, ANNA, true).await;
    assert!(own.contains("CONFLICT_OF_INTEREST"), "{own}");
    let approved = "UPDATE risk.suspicion_report SET state = 'approved',
        approved_by = prepared_by";
    world.denied(approved, "23514", "suspicion_report");
    let handed = "UPDATE risk.suspicion_report SET state = 'handed_over'";
    world.denied(handed, "WC003", "change of a report not allowed");
    assert_eq!(world.approve(8, CARA, true).await, "done");
    assert!(world.approve(9, CARA, false).await.contains("CHANGED"));
}

// Verifies: RSK-085, RSK-086, RSK-097.
#[tokio::test]
async fn a_held_payer_reads_nothing_new_and_a_dropped_report_opens_a_linked_case() {
    let world = World::new(&[watch("mule")]).await;
    world.suspicion("HOLD_EACH_PAYMENT").await;
    let held = world.decide(5, &payment(5, 100, PAYEE)).await;
    let plain = format!(
        "{:?} {:?} {:?}",
        held.decision, held.customer_class, held.challenge
    );
    assert_eq!(plain, "Hold Review None");
    assert_eq!(world.approve(6, CARA, false).await, "done");
    let linked = "SELECT c.state || ' ' || (c.assigned_to = r.prepared_by)::text
        FROM risk.case_link AS l JOIN risk.case_file AS c ON c.id = l.case_id
        JOIN risk.suspicion_report AS r ON r.case_id = l.other_id";
    assert_eq!(world.db.ask(linked), "assigned true");
    let old = "UPDATE risk.case_file SET result = 'no_suspicion' WHERE state = 'decided'";
    world.denied(old, "WC003", "a decided case stays");
}
