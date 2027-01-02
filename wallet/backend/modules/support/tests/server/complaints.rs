// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Complaints: receiving, dates and answers, attacked.

use kit_contract::{Caller, Refusal};
use kit_errors::GeneralError;
use kit_ids::{ComplaintId, StaffId};
use serde_json::json;
use support::{
    About, Alert, SupportApi, SupportComplaint, SupportComplaintState, SupportError, op,
};

use crate::calls::{general, not_found, own, refused};
use crate::world::{
    CLERK, CLERK_TWO, CUSTOMER, OTHER, PERSON, Result, STRANGER, World, admit, code, request, write,
};

pub(crate) const AGENT: (Caller, bool) = (Caller::Agent, false);
const CONFIRMATION: &str = "00000000-0000-4000-8000-000000000009";

pub(crate) fn invalid(field: &'static str) -> Refusal<SupportError> {
    general(GeneralError::InvalidRequest { field })
}

pub(crate) fn staff(who: (Caller, bool)) -> StaffId {
    let admitted = admit::<op::Escalate>(who, 1);
    admitted.principal().staff_id().unwrap()
}

impl World {
    pub(crate) async fn complain(
        &self,
        who: (Caller, bool),
        key: u8,
        category: &str,
        text: &str,
    ) -> Result<SupportComplaint> {
        let asked = json!({"category": category, "description": text, "language": "en"});
        let asked = request::<op::OpenComplaint>(&asked);
        write!(self, OpenComplaint, open_complaint, who, key, asked).map(|a| a.complaint)
    }

    /// A complaint of the customer about fees.
    pub(crate) async fn complaint(&self) -> ComplaintId {
        let made = self.complain(CUSTOMER, 90, "fees", "The fee is wrong");
        made.await.unwrap().complaint_id
    }

    pub(crate) async fn decide(
        &self,
        who: (Caller, bool),
        key: u8,
        id: ComplaintId,
        answer: &str,
        root: &str,
    ) -> Result<SupportComplaint> {
        let asked = json!({"complaintId": id.to_string(), "outcome": "SUPPORT_OUTCOME_UPHELD",
            "answer": answer, "reasonCode": "fee_error", "rootCause": root});
        let asked = request::<op::AnswerComplaint>(&asked);
        write!(self, AnswerComplaint, answer_complaint, who, key, asked).map(|a| a.complaint)
    }

    pub(crate) async fn escalate(&self, key: u8, id: ComplaintId) -> Result<SupportComplaint> {
        let asked = json!({"complaintId": id.to_string(), "reasonCode": "time"});
        let asked = request::<op::Escalate>(&asked);
        write!(self, Escalate, escalate, CLERK, key, asked).map(|a| a.complaint)
    }

    pub(crate) async fn withdraw(
        &self,
        who: (Caller, bool),
        key: u8,
        id: ComplaintId,
    ) -> Result<SupportComplaint> {
        let asked = request::<op::WithdrawComplaint>(&json!({"complaintId": id.to_string()}));
        write!(self, WithdrawComplaint, withdraw_complaint, who, key, asked).map(|a| a.complaint)
    }

    async fn tell_more(
        &self,
        who: (Caller, bool),
        key: u8,
        id: ComplaintId,
    ) -> Result<SupportComplaint> {
        let asked = json!({"complaintId": id.to_string(), "text": "PIN 4711, on Monday"});
        let asked = request::<op::AnswerQuestion>(&asked);
        write!(self, AnswerQuestion, answer_question, who, key, asked).map(|a| a.complaint)
    }

    pub(crate) async fn read_complaint(
        &self,
        who: (Caller, bool),
        id: ComplaintId,
    ) -> Result<SupportComplaint> {
        let asked = request::<op::GetComplaint>(&json!({"complaintId": id.to_string()}));
        let admitted = admit::<op::GetComplaint>(who, 1);
        let mut context = self.context();
        let answer = self.module.get_complaint(&mut context, &admitted, asked);
        answer.await.map(|a| a.complaint)
    }

    async fn register(
        &self,
        key: u8,
        source: &str,
        received: &str,
        text: &str,
    ) -> Result<SupportComplaint> {
        let asked = json!({"partyId": PERSON, "source": source, "category": "fees",
            "description": text, "receivedAt": received});
        let asked = request::<op::RegisterComplaint>(&asked);
        write!(
            self,
            RegisterComplaint,
            register_complaint, CLERK, key, asked
        )
        .map(|a| a.complaint)
    }

    pub(crate) async fn for_customer(&self, key: u8, party: &str) -> Result<String> {
        let asked = json!({"partyId": party, "category": "fees",
            "description": "The fee is wrong", "confirmationId": CONFIRMATION});
        let asked = request::<op::OpenComplaintFor>(&asked);
        write!(
            self,
            OpenComplaintFor,
            open_complaint_for, AGENT, key, asked
        )
        .map(|a| a.number.as_str().to_owned())
    }

    pub(crate) async fn sweep(&self) {
        self.module.sweep(&mut self.context()).await.unwrap();
    }

    pub(crate) fn column(&self, column: &str) -> String {
        self.db
            .ask(&format!("SELECT {column} FROM support.complaint"))
    }

    pub(crate) fn told(&self, kind: &str) -> String {
        self.db.ask(&format!(
            "SELECT count(*) FROM support.kit_outbox WHERE kind LIKE '%.{kind}.v%'"
        ))
    }

    /// The complaint was received `gone` hours ago and is due in `left` hours.
    pub(crate) fn age(&self, gone: i32, left: i32) {
        self.set(
            "complaint",
            &format!(
                "UPDATE support.complaint SET received_at = now() - interval '{gone} hours',
                     due_at = now() + interval '{left} hours'"
            ),
        );
    }
}

// Verifies: SUP-040, SUP-041.
#[tokio::test]
async fn number_and_date_come_with_the_registration_and_the_queue_gets_it() {
    let world = World::new().await;
    let made = world
        .complain(CUSTOMER, 1, "fees", "PIN 4711 was taken")
        .await;
    let made = made.unwrap();
    assert_eq!(made.number.as_str().len(), 11);
    // Received on Tuesday 1 December: the tenth business day is Tuesday the 15th.
    assert_eq!(made.due_at.to_string(), "2026-12-15T17:00:00.000Z");
    assert_eq!(made.state, SupportComplaintState::Received);
    assert_eq!(world.told("complaintReceived"), "1");
    world.age(0, 240);
    world.stub.state().cases_up = false;
    world.sweep().await;
    assert_eq!(world.stub.state().queued, []);
    world.stub.state().cases_up = true;
    world.sweep().await;
    world.sweep().await;
    let id = made.complaint_id.to_string();
    let queued = world.stub.state().queued.clone();
    assert_eq!(queued, [(id, "normal", "complaint_received".to_owned())]);
    // Nothing of the text of the customer stands readable.
    let stored = "SELECT count(*) FROM support.complaint
        WHERE encode(description, 'escape') LIKE '%4711%'";
    assert_eq!(world.db.ask(stored), "0");
}

// Verifies: SUP-040.
#[tokio::test]
async fn an_entry_by_staff_or_an_agent_keeps_the_date_of_receipt_and_needs_the_customer() {
    let world = World::new().await;
    let tomorrow = "2099-01-01T00:00:00.000Z";
    refused(
        world
            .register(1, "SUPPORT_SOURCE_LETTER", tomorrow, "The fee")
            .await,
        &invalid("receivedAt"),
    );
    let then = "2026-11-20T10:00:00.000Z";
    refused(
        world
            .register(2, "SUPPORT_SOURCE_APP", then, "The fee")
            .await,
        &invalid("source"),
    );
    own(
        world
            .register(3, "SUPPORT_SOURCE_LETTER", then, "card 4111111111111111")
            .await,
        SupportError::SecretInText,
    );
    let made = world.register(4, "SUPPORT_SOURCE_LETTER", then, "The fee is wrong");
    let made = made.await.unwrap();
    assert_eq!(made.received_at.to_string(), then);
    assert_eq!(made.due_at.to_string(), "2026-12-04T17:00:00.000Z");
    // An agent only with the confirmation of this customer, and each confirmation once.
    let other = World::new().await;
    not_found(other.for_customer(1, OTHER).await);
    other.for_customer(2, PERSON).await.unwrap();
    other.set(
        "complaint",
        "UPDATE support.complaint SET state = 'closed', outcome = 'withdrawn',
             root_cause = 'withdrawn', closed_at = now()",
    );
    refused(
        other.for_customer(3, PERSON).await,
        &invalid("confirmationId"),
    );
    assert_eq!(other.column("count(*)"), "1");
}

// Verifies: SUP-042.
#[tokio::test]
async fn without_a_calendar_or_a_category_no_date_is_guessed() {
    let world = World::new().await;
    refused(
        world.complain(CUSTOMER, 1, "cards", "text").await,
        &invalid("category"),
    );
    world.stub.state().settings.calendar = None;
    assert!(world.complain(CUSTOMER, 2, "fees", "text").await.is_err());
    assert_eq!(world.column("count(*)"), "0");
}

// Verifies: SUP-043.
// Example: SUP-043/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_second_complaint_about_the_same_is_refused_with_the_number() {
    let world = World::new().await;
    let (a, b) = tokio::join!(
        world.complain(CUSTOMER, 1, "fees", "once"),
        world.complain(CUSTOMER, 2, "fees", "twice")
    );
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    let number = a.as_ref().or(b.as_ref()).unwrap().number.clone();
    let open = SupportError::ComplaintAlreadyOpen { number };
    own(
        world.complain(CUSTOMER, 3, "fees", "thrice").await,
        open.clone(),
    );
    own(world.complain(CUSTOMER, 4, "fees", "again").await, open);
    world
        .complain(CUSTOMER, 5, "service", "other")
        .await
        .unwrap();
}

// Verifies: SUP-049.
#[tokio::test]
async fn nobody_reads_answers_or_withdraws_the_complaint_of_another_person() {
    let world = World::new().await;
    let id = world.complaint().await;
    world.set(
        "complaint",
        "UPDATE support.complaint SET state = 'waiting_customer', waiting_since = now()",
    );
    not_found(world.read_complaint(STRANGER, id).await);
    not_found(world.withdraw(STRANGER, 1, id).await);
    not_found(world.tell_more(STRANGER, 2, id).await);
    assert_eq!(world.column("state"), "waiting_customer");
    let replied = world.tell_more(CUSTOMER, 3, id).await.unwrap();
    assert_eq!(replied.state, SupportComplaintState::InProgress);
    assert_eq!(replied.answers, []);
    refused(
        world.tell_more(CUSTOMER, 4, id).await,
        &general(GeneralError::ChangedMeanwhile),
    );
    let gone = world.withdraw(CUSTOMER, 5, id).await.unwrap();
    assert_eq!(gone.state, SupportComplaintState::Closed);
    refused(
        world.withdraw(CUSTOMER, 6, id).await,
        &general(GeneralError::ChangedMeanwhile),
    );
    world.sweep().await;
    assert_eq!(world.stub.state().withdrawn, [id.to_string()]);
}

// Verifies: SUP-042.
#[tokio::test]
async fn the_database_keeps_the_dates_and_steps_also_from_the_module() {
    let world = World::new().await;
    world.complaint().await;
    let kept = "WC003: what was received and the date of answer stay";
    for change in [
        "due_at = due_at + interval '1 day'",
        "received_at = received_at + interval '1 day'",
    ] {
        let why = world.refusal(&format!("UPDATE support.complaint SET {change}"));
        assert!(why.contains(kept), "{why}");
    }
    let why = world.refusal(
        "UPDATE support.complaint SET reopened_at = now(),
             reopen_due_at = now() + interval '9 days'",
    );
    assert!(why.contains("WC003: the date of answer stays"), "{why}");
    let why = world.refusal(
        "UPDATE support.complaint SET state = 'closed', outcome = 'rejected', root_cause = 'x',
             step_by = 'x'",
    );
    assert!(why.contains("only a withdrawn complaint"), "{why}");
    for statement in [
        "DELETE FROM support.complaint",
        "UPDATE support.case_step SET actor = 'x'",
        "DELETE FROM support.case_step",
        "UPDATE support.case_statement SET side = 'customer'",
        "DELETE FROM support.case_outbox",
        "INSERT INTO support.complaint (id) VALUES (gen_random_uuid())",
    ] {
        let why = world.refusal(statement);
        assert!(why.contains("42501"), "{statement}: {why}");
    }
}

// Verifies: SUP-042, SUP-044.
// Example: SUP-044/a.
#[tokio::test]
async fn half_four_fifths_and_the_whole_time_are_seen_also_while_waiting() {
    let world = World::new().await;
    world.complaint().await;
    world.age(120, 119);
    world.sweep().await;
    world.sweep().await;
    assert_eq!(world.stub.state().alerts, [Alert::ComplaintsUnclaimed(1)]);
    world.age(196, 44);
    world.sweep().await;
    world.sweep().await;
    assert_eq!(world.stub.state().alerts[1..], [Alert::ComplaintsLate(1)]);
    let last = world.stub.state().queued.last().cloned().unwrap();
    assert_eq!((last.1, last.2.as_str()), ("high", "time_running_out"));
    // The time does not stop while the customer is asked.
    world.set(
        "complaint",
        "UPDATE support.complaint SET state = 'waiting_customer', waiting_since = now()",
    );
    world.age(240, -1);
    world.sweep().await;
    world.sweep().await;
    assert_eq!(world.column("state || level"), "escalated2");
    assert_eq!(world.told("complaintEscalated"), "1");
    let told =
        "SELECT count(*) FROM support.kit_outbox WHERE kind = 'support.complaintEscalated.v1'
        AND data::jsonb->>'partyId' LIKE 'pty\\_%'";
    assert_eq!(world.db.ask(told), "1");
    assert_eq!(
        world.stub.state().alerts[2..],
        [Alert::ComplaintsOverdue(1)]
    );
    let last = world.stub.state().queued.last().cloned().unwrap();
    assert_eq!(last.1, "critical");
}

// Verifies: SUP-045.
#[tokio::test]
async fn one_intermediate_notice_is_sent_when_little_time_remains() {
    let world = World::new().await;
    world.complaint().await;
    world.age(100, 49);
    world.sweep().await;
    assert_eq!(world.told("complaintDelayed"), "0");
    world.age(100, 47);
    world.sweep().await;
    world.sweep().await;
    assert_eq!(world.told("complaintDelayed"), "1");
}

// Verifies: SUP-046, SUP-084.
#[tokio::test]
async fn an_answer_states_reason_and_the_way_on_and_is_released() {
    let world = World::new().await;
    let id = world.complaint().await;
    own(
        world.decide(CLERK, 1, id, "Paid back", "unknown").await,
        SupportError::AnswerIncomplete,
    );
    own(
        world
            .decide(CLERK, 2, id, "Call 0911223344", "tariff")
            .await,
        SupportError::SecretInText,
    );
    world.stub.state().settings.authority = None;
    assert!(
        world
            .decide(CLERK, 3, id, "Paid back", "tariff")
            .await
            .is_err()
    );
    world.stub.state().settings.authority = Some("The ombudsman".to_owned());
    let (a, b) = tokio::join!(
        world.decide(CLERK, 4, id, "Paid back", "tariff"),
        world.decide(CLERK_TWO, 5, id, "Paid back", "tariff")
    );
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    let answered = a.or(b).unwrap();
    assert_eq!(answered.state, SupportComplaintState::Answered);
    assert_eq!(answered.answers.len(), 1);
    assert_eq!(world.told("complaintAnswered"), "1");
    world.sweep().await;
    let released = world.stub.state().released.clone();
    let wanted = ["upheld", "Paid back", "The ombudsman"].map(str::to_owned);
    let [outcome, words, authority] = wanted;
    assert_eq!(released, [(outcome, words, authority)]);
    assert_eq!(world.column("answer_document"), "doc-1");
}

// Verifies: SUP-049.
// Example: SUP-049/a.
#[tokio::test]
async fn who_is_complained_about_neither_sees_nor_handles_the_case() {
    let world = World::new().await;
    world.stub.state().about = Some(About {
        staff: Some(staff(CLERK)),
        team: None,
    });
    let id = world.complaint().await;
    not_found(world.read_complaint(CLERK, id).await);
    world.read_complaint(CLERK_TWO, id).await.unwrap();
    own(world.escalate(1, id).await, SupportError::HandlerExcluded);
    own(
        world.decide(CLERK, 2, id, "Fine", "tariff").await,
        SupportError::HandlerExcluded,
    );
    let told = Alert::HandlerExcluded(staff(CLERK));
    assert_eq!(world.stub.state().alerts, [told.clone(), told]);
    assert_eq!(world.column("state"), "received");
    // Each try stays in the database, although its change was rolled back.
    let kept = format!(
        "SELECT count(*) FROM support.case_step WHERE step = 'handling_refused' AND actor = '{}'",
        staff(CLERK)
    );
    assert_eq!(world.db.ask(&kept), "2");
    // Also a team: its members are kept out, and the case is not put into it.
    let team = World::new().await;
    team.stub.state().about = Some(About {
        staff: None,
        team: Some(code("general")),
    });
    let id = team.complaint().await;
    assert_eq!(team.column("team"), "cards");
    not_found(team.read_complaint(CLERK, id).await);
    own(team.escalate(1, id).await, SupportError::HandlerExcluded);
    let why = team.refusal("UPDATE support.complaint SET team = 'general'");
    assert!(why.contains("23514"), "{why}");
}

// Verifies: SUP-049.
#[tokio::test]
async fn staff_who_are_concerned_or_decided_before_do_not_answer() {
    let world = World::new().await;
    let id = world.complaint().await;
    world.stub.state().conflicted = Some(true);
    not_found(world.decide(CLERK, 1, id, "Fine", "tariff").await);
    world.stub.state().conflicted = None;
    assert!(world.decide(CLERK, 2, id, "Fine", "tariff").await.is_err());
    assert_eq!(world.column("state"), "received");
    world.stub.state().conflicted = Some(false);
    world.decide(CLERK, 3, id, "No", "tariff").await.unwrap();
    // Opened again, who decided does not decide a second time, also by a direct write.
    world.set(
        "complaint",
        "UPDATE support.complaint SET state = 'reopened', reopened_at = now(),
             reopen_due_at = now() + interval '5 days'",
    );
    own(
        world.decide(CLERK, 4, id, "No again", "tariff").await,
        SupportError::HandlerExcluded,
    );
    let by = staff(CLERK);
    let why = world.refusal(&format!(
        "UPDATE support.complaint SET state = 'escalated', level = 2, step_by = 'x';
         UPDATE support.complaint SET state = 'answered', answered_by = '{by}', step_by = 'x'"
    ));
    assert!(why.contains("who answered before"), "{why}");
    world
        .decide(CLERK_TWO, 5, id, "Yes", "tariff")
        .await
        .unwrap();
}

// Verifies: SUP-089.
#[tokio::test]
async fn an_agent_needs_the_confirmation_of_the_customer_and_sees_only_the_number() {
    let world = World::new().await;
    let refused = world.for_customer(1, OTHER).await;
    assert!(refused.is_err(), "not confirmed on the own phone");
    let count = "SELECT count(*) FROM support.complaint";
    assert_eq!(world.db.ask(count), "0");
    let number = world.for_customer(2, PERSON).await.unwrap();
    let id = world.column("replace(id::text, '-', '')");
    let id = u128::from_str_radix(&id, 16).unwrap();
    let id = ComplaintId::from_bytes(id.to_be_bytes()).unwrap();
    let at_outlet = (Caller::Agent, true);
    assert!(world.read_complaint(at_outlet, id).await.is_err());
    let own = world.read_complaint(CUSTOMER, id).await.unwrap();
    assert_eq!(own.number.as_str(), number);
}
