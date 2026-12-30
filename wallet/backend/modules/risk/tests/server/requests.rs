// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Requests for information, and what time does to a held payment.

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Declared, Refusal, UuidText, Value, Wire};
use risk::{RiskApi, RiskError, op};

use crate::faults::{PAYEE, hold_large};
use crate::staff::{ANNA, BORIS, CARA, by, code, request, run};
use crate::world::{PARTY, World, payment};

fn customer<O: Declared>(another: bool, key: u32) -> Admitted<O> {
    let ask = Ask::new(O::OPERATION, Caller::Customer).unwrap();
    let ask = if another { ask.another() } else { ask };
    let key = UuidText::parse(&format!("00000000-0000-4000-9000-{key:012}")).unwrap();
    Admitted::check(&ask.call().unwrap().with_key(key)).unwrap()
}

fn person() -> String {
    let call = customer::<op::AnswerInformationRequest>(false, 1);
    call.principal().party().unwrap().to_string()
}

impl World {
    /// A held payment of this person, claimed by Anna, and a question to them.
    pub(crate) async fn asked(&self) -> String {
        let mut paid = payment(1, 5_000, PAYEE);
        paid["partyId"] = person().into();
        self.outcome(1, &paid).await;
        assert_eq!(self.claim(1, "held_movement", ANNA).await, "done");
        let id = self.case_of("held_movement").0;
        let call = by::<op::RequestInformation>(ANNA, None, 2);
        let body = request::<op::RequestInformation>(serde_json::json!({"caseId":id,
            "partyId":person(),"reasonCode":"source",
            "asked":["RISK_ASKED_ITEM_SOURCE_OF_MONEY"]}));
        assert_eq!(code(run!(self, request_information, call, body)), "done");
        self.db.ask("SELECT id FROM risk.information_request")
    }

    async fn answered(&self, another: bool, key: u32, id: &str, send: bool) -> String {
        let call = customer::<op::AnswerInformationRequest>(another, key);
        let body: Value = serde_json::json!({"requestId":id,"text":"salary","send":send});
        let body = request::<op::AnswerInformationRequest>(body);
        code(run!(self, answer_information_request, call, body))
    }

    async fn viewed(&self, another: bool, id: &str) -> String {
        let call = customer::<op::GetInformationRequest>(another, 9);
        let body = serde_json::json!({ "requestId": id });
        let body = <op::GetInformationRequest as Declared>::Request::accept(body).unwrap();
        let mut ctx = self.context();
        let found: Result<_, Refusal<RiskError>> = self
            .module
            .get_information_request(&mut ctx, &call, body)
            .await;
        code(found)
    }

    fn case_state(&self) -> String {
        self.db.ask(
            "SELECT state || ' ' || (due_at > at + interval '9 hours')::text
             FROM risk.case_file WHERE kind = 'held_movement'",
        )
    }
}

// Verifies: RSK-096.
#[tokio::test]
async fn only_the_person_asked_answers_and_the_deadline_stands_still() {
    let world = World::new(&[hold_large()]).await;
    let id = world.asked().await;
    assert_eq!(world.case_state(), "waiting true");
    assert!(world.viewed(true, &id).await.contains("NOT_FOUND"));
    assert!(
        world
            .answered(true, 3, &id, true)
            .await
            .contains("NOT_FOUND")
    );
    assert_eq!(world.viewed(false, &id).await, "done");
    let moved = "UPDATE risk.case_file SET due_at = now() + interval '30 days'";
    world.denied(moved, "WC003", "a deadline is not moved");
    assert_eq!(world.answered(false, 4, &id, true).await, "done");
    // Claimed again, and the unused time is taken back.
    assert_eq!(world.case_state(), "assigned false");
    assert!(
        world
            .answered(false, 5, &id, true)
            .await
            .contains("REQUEST_CLOSED")
    );
    let again = "UPDATE risk.information_request SET state = 'asked'";
    world.denied(again, "WC003", "a request that has ended stays");
    let kept = "SELECT kind FROM risk.evidence WHERE added_by LIKE 'pty_%'";
    assert_eq!(world.db.ask(kept), "note");
}

// Verifies: RSK-096.
#[tokio::test]
async fn a_request_past_its_date_is_closed() {
    let world = World::new(&[hold_large()]).await;
    let id = world.asked().await;
    world.tamper("UPDATE risk.information_request SET answer_by = now() - interval '1 second'");
    assert!(
        world
            .answered(false, 3, &id, true)
            .await
            .contains("REQUEST_CLOSED")
    );
    let late = "UPDATE risk.information_request SET state = 'answered'";
    world.denied(late, "WC003", "a request that has ended stays");
    world.upkeep().await;
    let state = "SELECT state FROM risk.information_request";
    assert_eq!(world.db.ask(state), "closed");
}

// Verifies: RSK-095, RSK-091, RSK-093.
#[tokio::test]
async fn a_held_payment_past_its_deadline_is_rejected_once() {
    let world = World::new(&[hold_large()]).await;
    world.around.settings.lock().unwrap().release_limit = Some(9_000);
    world.outcome(1, &payment(1, 5_000, PAYEE)).await;
    assert_eq!(world.claim(1, "held_movement", ANNA).await, "done");
    world.tamper("UPDATE risk.case_file SET due_at = now() - interval '1 second'");
    let none = serde_json::json!({});
    let step = ("DECIDE", "RELEASE");
    let late = world.decide_on(2, "held_movement", (ANNA, Some(BORIS)), step, none);
    assert_ne!(late.await, "done");
    world.upkeep().await;
    world.upkeep().await;
    let decided = "SELECT state || ' ' || result || ' ' || reason_code FROM risk.case_file";
    assert_eq!(world.db.ask(decided), "decided reject deadline");
    let told = "SELECT count(*) FROM risk.kit_outbox WHERE kind LIKE 'risk.movementRejected%'";
    assert_eq!(world.db.ask(told), "1");
    assert_eq!(
        world.outcome(1, &payment(1, 5_000, PAYEE)).await,
        risk::RiskOutcome::Hold
    );
    assert_eq!(PARTY.len(), person().len());
}

impl World {
    async fn closed(&self, who: &str, key: u32, id: &str, reason: &str) -> String {
        let call = by::<op::CloseInformationRequest>(who, None, key);
        let body = serde_json::json!({"requestId":id,"reasonCode":reason});
        let body = request::<op::CloseInformationRequest>(body);
        code(run!(self, close_information_request, call, body))
    }
}

// Verifies: RSK-096, RSK-092.
#[tokio::test]
async fn a_request_is_closed_once_and_not_by_one_concerned() {
    let world = World::new(&[hold_large()]).await;
    let id = world.asked().await;
    let close = <op::CloseInformationRequest as Declared>::OPERATION;
    assert!(Ask::new(close, Caller::Customer).is_none());
    assert!(Ask::new(close, Caller::System).is_none());
    world.link(CARA, &person(), PAYEE);
    let own = world.closed(CARA, 3, &id, "enough").await;
    assert!(own.contains("NOT_FOUND"), "{own}");
    world.link(CARA, "none", PAYEE);
    let related = world.closed(CARA, 4, &id, "enough").await;
    assert!(related.contains("CONFLICT_OF_INTEREST"), "{related}");
    assert_eq!(world.closed(ANNA, 5, &id, "enough").await, "done");
    assert_eq!(world.closed(ANNA, 5, &id, "enough").await, "done");
    let other = world.closed(ANNA, 5, &id, "other").await;
    assert!(other.contains("KEY_REUSED"), "{other}");
    let again = world.closed(ANNA, 6, &id, "enough").await;
    assert!(again.contains("REQUEST_CLOSED"), "{again}");
    assert_eq!(world.case_state(), "assigned false");
    let late = world.answered(false, 7, &id, true).await;
    assert!(late.contains("REQUEST_CLOSED"), "{late}");
}
