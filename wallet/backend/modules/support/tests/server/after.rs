// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! After the answer: reopening, the own list, compensation, the claim and the report.

use kit_contract::{Caller, Refusal};
use kit_ids::{ComplaintId, Instant, MovementId};
use kit_money::{Currency, Money};
use serde_json::json;
use support::{
    About, AdjustmentAnswer, Compensation, ListOwnCasesResponse, SupportApi, SupportComplaint,
    SupportComplaintState, SupportError, op,
};

use crate::calls::{general, not_found, own, refused};
use crate::complaints::{invalid, staff};
use crate::world::{
    CLERK, CLERK_TWO, CUSTOMER, Result, STRANGER, World, admit, code, request, write,
};

const MOVEMENT: &str = "mov_01m8qedc00e008000000000001";

fn money(minor: i64) -> Money {
    Money::new(Currency::parse("USD").unwrap(), minor)
}

impl World {
    async fn reopen(
        &self,
        who: (Caller, bool),
        key: u8,
        id: ComplaintId,
    ) -> Result<SupportComplaint> {
        let asked = json!({"complaintId": id.to_string(), "reason": "I do not agree"});
        let asked = request::<op::ReopenComplaint>(&asked);
        write!(self, ReopenComplaint, reopen_complaint, who, key, asked).map(|a| a.complaint)
    }

    async fn own_cases(&self, who: (Caller, bool)) -> ListOwnCasesResponse {
        let asked = request::<op::ListOwnCases>(&json!({}));
        let admitted = admit::<op::ListOwnCases>(who, 1);
        let mut context = self.context();
        let answer = self.module.list_own_cases(&mut context, &admitted, asked);
        answer.await.unwrap()
    }

    /// A complaint that was answered and upheld.
    pub(crate) async fn answered(&self) -> ComplaintId {
        let id = self.complaint().await;
        self.decide(CLERK, 91, id, "Paid back", "tariff")
            .await
            .unwrap();
        id
    }

    pub(crate) async fn compensate(
        &self,
        id: ComplaintId,
        who: (Caller, bool),
        minor: i64,
    ) -> core::result::Result<Compensation, Refusal<SupportError>> {
        let mut context = self.context();
        let by = staff(who);
        let asked = self.module.compensate(&mut context, id, by, money(minor));
        asked.await
    }
}

// Verifies: SUP-047.
#[tokio::test]
async fn a_complaint_is_reopened_once_by_its_owner_with_a_new_date() {
    let world = World::new().await;
    let id = world.answered().await;
    not_found(world.reopen(STRANGER, 1, id).await);
    let again = world.reopen(CUSTOMER, 2, id).await.unwrap();
    assert_eq!(again.state, SupportComplaintState::InProgress);
    // Half of ten business days from Tuesday 1 December.
    assert_eq!(again.due_at.to_string(), "2026-12-08T17:00:00.000Z");
    assert_eq!(again.outcome, None);
    world
        .decide(CLERK_TWO, 3, id, "Still paid", "tariff")
        .await
        .unwrap();
    own(
        world.reopen(CUSTOMER, 4, id).await,
        SupportError::ReopenTooLate,
    );
    for change in [
        "state = 'reopened', step_by = 'x'",
        "reopen_due_at = reopen_due_at + interval '1 day'",
    ] {
        let why = world.refusal(&format!("UPDATE support.complaint SET {change}"));
        assert!(why.contains("WC003"), "{change}: {why}");
    }
}

// Verifies: SUP-047.
// Example: SUP-047/a.
#[tokio::test]
async fn after_the_window_a_new_complaint_is_offered_and_linked() {
    let world = World::new().await;
    let id = world.answered().await;
    let old = "UPDATE support.complaint SET answered_at = now() - interval '91 days'";
    world.set("complaint", old);
    let why = world.refusal(
        "UPDATE support.complaint SET state = 'reopened', step_by = 'x',
             reopen_due_at = now() + interval '5 days'",
    );
    assert!(why.contains("reopened once and in time"), "{why}");
    let old = "UPDATE support.complaint SET answered_at = now() - interval '31 days'";
    world.set("complaint", old);
    // The window that the settings gave holds also against a direct write (30 days here).
    let why = world.refusal(
        "UPDATE support.complaint SET state = 'reopened', step_by = 'x',
             reopen_due_at = now() + interval '5 days'",
    );
    assert!(why.contains("reopened once and in time"), "{why}");
    let why = world.refusal("UPDATE support.complaint SET reopen_window = interval '90 days'");
    assert!(why.contains("who answered and when stay"), "{why}");
    own(
        world.reopen(CUSTOMER, 1, id).await,
        SupportError::ReopenTooLate,
    );
    // Also after the end of the window has closed it.
    world.sweep().await;
    assert_eq!(world.column("state"), "closed");
    own(
        world.reopen(CUSTOMER, 2, id).await,
        SupportError::ReopenTooLate,
    );
    let next = world.complain(CUSTOMER, 3, "fees", "Again").await.unwrap();
    let linked = format!(
        "SELECT count(*) FROM support.complaint WHERE previous_id IS NOT NULL
             AND number = '{}'",
        next.number.as_str()
    );
    assert_eq!(world.db.ask(&linked), "1");
}

// Verifies: SUP-051.
#[tokio::test]
async fn the_own_list_shows_open_cases_first_and_nothing_of_others() {
    let world = World::new().await;
    let first = world.answered().await;
    let second = world
        .complain(CUSTOMER, 2, "service", "Slow")
        .await
        .unwrap();
    let cases = world.own_cases(CUSTOMER).await.cases;
    let ids: Vec<String> = cases.iter().map(|c| c.case_id.to_string()).collect();
    let wanted = [second.complaint_id.to_string(), first.to_string()];
    assert_eq!(ids, wanted);
    assert_eq!(cases[1].state, code("answered"));
    assert_eq!(world.own_cases(STRANGER).await.cases, []);
}

// Verifies: SUP-049.
// Example: SUP-049/a.
#[tokio::test]
async fn a_claim_by_who_is_complained_about_is_refused_and_recorded() {
    let world = World::new().await;
    world.stub.state().about = Some(About {
        staff: Some(staff(CLERK)),
        team: None,
    });
    let id = world.complaint().await;
    let mut context = world.context();
    let tried = world.module.assigned(&mut context, id, staff(CLERK)).await;
    let excluded = Refusal::from(SupportError::HandlerExcluded);
    assert_eq!(
        format!("{tried:?}"),
        format!("{:?}", Err::<(), _>(excluded))
    );
    let recorded = "SELECT count(*) FROM support.case_step WHERE step = 'assignment_refused'";
    assert_eq!(world.db.ask(recorded), "1");
    let by = staff(CLERK);
    let why = world.refusal(&format!("UPDATE support.complaint SET assignee = '{by}'"));
    assert!(why.contains("23514"), "{why}");
    let taken = world.module.assigned(&mut context, id, staff(CLERK_TWO));
    taken.await.unwrap();
    assert_eq!(world.column("state"), "checking");
    // A claimed case is not reported as unclaimed.
    world.age(130, 110);
    world.sweep().await;
    assert_eq!(world.stub.state().alerts, []);
}

// Verifies: SUP-048.
#[tokio::test]
async fn compensation_keeps_its_limit_needs_two_persons_and_pays_once() {
    let world = World::new().await;
    let id = world.answered().await;
    let amount = invalid("amount");
    // None is allowed unless the institution sets a limit.
    refused(world.compensate(id, CLERK, 1).await.map(drop_it), &amount);
    world.stub.state().settings.compensation_max = Some(money(500));
    refused(world.compensate(id, CLERK, 501).await.map(drop_it), &amount);
    refused(world.compensate(id, CLERK, -1).await.map(drop_it), &amount);
    // No answer: neither paid nor refused, and asked again with the same key.
    let waiting = Compensation::Waiting;
    assert_eq!(world.compensate(id, CLERK, 500).await.unwrap(), waiting);
    assert_eq!(world.compensate(id, CLERK_TWO, 500).await.unwrap(), waiting);
    refused(
        world.compensate(id, CLERK, 400).await.map(drop_it),
        &general(kit_errors::GeneralError::ChangedMeanwhile),
    );
    let both = [(500, staff(CLERK)), (500, staff(CLERK))];
    assert_eq!(world.stub.state().adjustments, both);
    let movement = MovementId::parse(MOVEMENT).unwrap();
    world.stub.state().adjustment = Some(AdjustmentAnswer::Approved {
        movement,
        approved_by: staff(CLERK),
    });
    refused(
        world.compensate(id, CLERK, 500).await.map(drop_it),
        &general(kit_errors::GeneralError::NotAllowed),
    );
    assert_eq!(world.column("compensation_movement_id IS NULL"), "t");
    let by = staff(CLERK);
    let why = world.refusal(&format!(
        "UPDATE support.compensation SET state = 'approved', approved_by = '{by}',
             movement_id = gen_random_uuid()"
    ));
    assert!(why.contains("23514"), "{why}");
    let why = world.refusal(
        "INSERT INTO support.compensation (complaint_id, amount, currency, asked_by)
         VALUES (gen_random_uuid(), 9, 'USD', 'x')",
    );
    assert!(why.contains("42501"), "{why}");
    let why =
        world.refusal("UPDATE support.complaint SET compensation_movement_id = gen_random_uuid()");
    assert!(why.contains("only the approved movement"), "{why}");
    world.stub.state().adjustment = Some(AdjustmentAnswer::Approved {
        movement,
        approved_by: staff(CLERK_TWO),
    });
    let paid = Compensation::Paid(movement);
    assert_eq!(world.compensate(id, CLERK, 500).await.unwrap(), paid);
    let asked = world.stub.state().adjustments.len();
    assert_eq!(world.compensate(id, CLERK, 500).await.unwrap(), paid);
    assert_eq!(world.stub.state().adjustments.len(), asked);
}

fn drop_it(_: Compensation) {}

// Verifies: SUP-048.
#[tokio::test]
async fn a_rejected_complaint_is_not_compensated() {
    let world = World::new().await;
    let id = world.answered().await;
    world.stub.state().settings.compensation_max = Some(money(500));
    let rejected = "UPDATE support.complaint SET outcome = 'rejected'";
    world.set("complaint", rejected);
    refused(
        world.compensate(id, CLERK, 5).await.map(drop_it),
        &general(kit_errors::GeneralError::ChangedMeanwhile),
    );
    assert_eq!(world.stub.state().adjustments, []);
}

// Verifies: SUP-050.
#[tokio::test]
async fn the_report_counts_outcomes_and_root_causes_without_persons() {
    let world = World::new().await;
    let id = world.answered().await;
    world.reopen(CUSTOMER, 1, id).await.unwrap();
    world
        .complain(CUSTOMER, 2, "service", "Slow")
        .await
        .unwrap();
    let from = Instant::parse("2026-12-01T00:00:00.000Z").unwrap();
    let to = Instant::parse("2027-01-01T00:00:00.000Z").unwrap();
    let mut context = world.context();
    let rows = world.module.monthly_report(&mut context, from, to);
    let rows = rows.await.unwrap();
    let fees = &rows[0];
    assert_eq!(fees.category, "fees");
    assert_eq!(fees.root_cause.as_deref(), Some("tariff"));
    assert_eq!((fees.complaints, fees.reopened, fees.answered), (1, 1, 1));
    assert_eq!((rows.len(), rows[1].outcome.clone()), (2, None));
}
