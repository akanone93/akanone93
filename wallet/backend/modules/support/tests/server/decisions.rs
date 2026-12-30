// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The other side, the decision, carrying it out once, and the appeal.

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Approval, Caller, Declared, UuidText};
use kit_errors::GeneralError;
use kit_ids::DisputeId;
use serde_json::json;
use support::{Act, SupportApi, SupportDispute, SupportDisputeState, SupportError, op};

use crate::calls::{general, not_found, own, refused};
use crate::disputes::{mov, xaf};
use crate::world::{CLERK, CLERK_TWO, CUSTOMER, Result, STRANGER, World, request, write};

/// The decision of one person, or of two where `twice`.
pub(crate) fn signed(who: (Caller, bool), twice: bool, key: u8) -> Admitted<op::DecideDispute> {
    let operation = op::DecideDispute::OPERATION;
    let mut ask = Ask::new(operation, who.0).unwrap();
    if who.1 {
        ask = ask.another();
    }
    if twice {
        ask = ask.showing(&[Approval::FourEyes, Approval::Reason]);
    }
    let key = UuidText::parse(&format!("00000000-0000-4000-8000-0000000000{key:02}")).unwrap();
    Admitted::check(&ask.call().unwrap().with_key(key)).unwrap()
}

impl World {
    pub(crate) async fn settle(
        &self,
        admitted: Admitted<op::DecideDispute>,
        id: DisputeId,
        result: &str,
        minor: i64,
    ) -> Result<SupportDispute> {
        self.settle_for(admitted, id, (result, "proof"), minor)
            .await
    }

    /// With a reason of the caller.
    pub(crate) async fn settle_for(
        &self,
        admitted: Admitted<op::DecideDispute>,
        id: DisputeId,
        (result, reason): (&str, &str),
        minor: i64,
    ) -> Result<SupportDispute> {
        let asked = json!({"disputeId": id.to_string(),
            "result": format!("SUPPORT_RESULT_{}", result.to_uppercase()),
            "amount": {"currencyCode": "XAF", "minorUnits": minor.to_string()},
            "reasonCode": reason, "text": "We have looked at it"});
        let asked = request::<op::DecideDispute>(&asked);
        let mut context = self.context();
        let api = &self.module;
        context
            .transaction_boxed(kit_db::Cause::operation("support.Test"), |tx| {
                let (admitted, asked) = (&admitted, asked.clone());
                Box::pin(async move {
                    api.decide_dispute(tx, admitted, asked)
                        .await
                        .map_err(crate::world::Stop::from)
                })
            })
            .await
            .map(|a| a.dispute)
            .map_err(crate::world::Stop::refusal)
    }

    async fn counter(&self, who: (Caller, bool), key: u8, id: DisputeId) -> Result<SupportDispute> {
        let asked = json!({"disputeId": id.to_string(), "statement": "It was sent",
            "accept": false});
        let asked = request::<op::AnswerDispute>(&asked);
        write!(self, AnswerDispute, answer_dispute, who, key, asked).map(|a| a.dispute)
    }

    async fn appeal(&self, who: (Caller, bool), key: u8, id: DisputeId) -> Result<SupportDispute> {
        let asked = json!({"disputeId": id.to_string(), "reason": "I do not agree"});
        let asked = request::<op::AppealDispute>(&asked);
        write!(self, AppealDispute, appeal_dispute, who, key, asked).map(|a| a.dispute)
    }

    /// A dispute that waits for its decision.
    async fn deciding(&self, kind: &str) -> DisputeId {
        let made = self.open(CUSTOMER, 80, 1, kind).await.unwrap();
        self.work().await;
        if self.number("SELECT state FROM support.dispute") == "waiting_other_side" {
            let past = "UPDATE support.dispute SET other_due_at = now() - interval '1 second'";
            self.set("dispute", past);
            self.work().await;
        }
        made.dispute_id
    }

    pub(crate) fn told_of(&self, code: &str) -> usize {
        let notices = self.stub.state().dispute.notices.clone();
        notices.iter().filter(|n| n.code.as_str() == code).count()
    }

    pub(crate) fn money(&self) -> String {
        self.number(
            "SELECT coalesce(string_agg(concat_ws(' ', act, round, amount, state,
                 confirmed_at IS NOT NULL), ',' ORDER BY asked_at, act), '')
             FROM support.dispute_money",
        )
    }
}

// Verifies: SUP-066.
// Example: SUP-066/a.
#[tokio::test]
async fn the_other_side_is_asked_without_customer_data_and_silence_leads_to_a_decision() {
    let world = World::new().await;
    let id = world
        .open(CUSTOMER, 1, 1, "twice")
        .await
        .unwrap()
        .dispute_id;
    world.work().await;
    world.work().await;
    let asked = world.stub.state().dispute.questions.clone();
    assert_eq!(asked.len(), 1);
    assert_eq!((asked[0].amount, asked[0].movement), (xaf(5000), mov(1)));
    let seen = world.read_dispute(STRANGER, id).await.unwrap();
    assert_eq!(seen.state, SupportDisputeState::WaitingOther);
    assert_eq!(seen.party_id, asked[0].party);
    assert_eq!(seen.statements, []);
    not_found(world.counter(CUSTOMER, 2, id).await);
    let later = "UPDATE support.dispute SET other_due_at = other_due_at + interval '1 day'";
    let why = world.refusal(later);
    assert!(why.contains("WC003"), "{why}");
    let past = "UPDATE support.dispute SET other_due_at = now() - interval '1 second'";
    world.set("dispute", past);
    refused(
        world.counter(STRANGER, 3, id).await,
        &general(GeneralError::ChangedMeanwhile),
    );
    world.work().await;
    assert_eq!(
        world.number("SELECT state FROM support.dispute"),
        "deciding"
    );
}

// Verifies: SUP-067, SUP-070.
#[tokio::test]
async fn a_decision_needs_its_persons_and_an_appeal_another_one_once() {
    let world = World::new().await;
    let id = world.deciding("not_me").await;
    let one = world
        .settle(signed(CLERK, false, 1), id, "refused", 0)
        .await;
    refused(one, &general(GeneralError::ApprovalRequired));
    world.stub.state().conflicted = Some(true);
    not_found(world.settle(signed(CLERK, true, 2), id, "refused", 0).await);
    world.stub.state().conflicted = Some(false);
    let alone = world.refusal(
        "UPDATE support.dispute SET state = 'decided', round = 1, result = 'refused',
             result_amount = 0, reason_code = 'x', decided_by = 'stf_x', step_by = 'x',
             appeal_window = interval '30 days'",
    );
    assert!(alone.contains("23514"), "{alone}");
    // Reported at once, the customer is refused: the payment was authorised.
    let decided = world.settle(signed(CLERK, true, 3), id, "refused", 0).await;
    assert_eq!(decided.unwrap().state, SupportDisputeState::Decided);
    let again = world.appeal(CUSTOMER, 4, id).await.unwrap();
    assert_eq!(again.state, SupportDisputeState::Deciding);
    // Who decided, or approved, does not decide the appeal.
    own(
        world
            .settle(signed(CLERK_TWO, true, 5), id, "refused", 0)
            .await,
        SupportError::HandlerExcluded,
    );
    world.set(
        "case_step",
        "UPDATE support.case_step SET actor = 'stf_gone' WHERE step IN ('decided', 'approved')",
    );
    world
        .settle(signed(CLERK, true, 6), id, "refused", 0)
        .await
        .unwrap();
    own(
        world.appeal(CUSTOMER, 7, id).await,
        SupportError::AppealNotPossible,
    );
    let second = world.refusal(
        "UPDATE support.dispute SET state = 'appealed', step_by = 'x', step_reason = 'customer'",
    );
    assert!(second.contains("appeals once and in time"), "{second}");
    let old = "UPDATE support.dispute SET decided_at = now() - interval '31 days'";
    world.set("dispute", old);
    world.set(
        "case_step",
        "DELETE FROM support.case_step WHERE step = 'appealed'",
    );
    own(
        world.appeal(CUSTOMER, 8, id).await,
        SupportError::AppealNotPossible,
    );
    world.work().await;
    assert_eq!(world.number("SELECT state FROM support.dispute"), "closed");
}

// Verifies: SUP-068.
// Example: SUP-068/a.
#[tokio::test]
async fn a_result_is_carried_out_once_and_closes_only_when_completed() {
    let world = World::new().await;
    let id = world.deciding("twice").await;
    world.stub.state().dispute.owner = None;
    let much = world
        .settle(signed(CLERK, false, 1), id, "reversal", 5001)
        .await;
    refused(
        much,
        &general(GeneralError::InvalidRequest { field: "amount" }),
    );
    world
        .settle(signed(CLERK, false, 2), id, "reversal", 5000)
        .await
        .unwrap();
    for _ in 0..3 {
        world.work().await;
    }
    assert_eq!(world.money(), "reversal 1 5000 asked f");
    assert_eq!(world.told_of("payment_delayed"), 1);
    let other = "INSERT INTO support.dispute_money (dispute_id, act, round, amount)
        SELECT id, 'refund', 1, 5000 FROM support.dispute";
    let why = world.refusal(other);
    assert!(why.contains("only the decided result"), "{why}");
    let twice = "INSERT INTO support.dispute_money (dispute_id, act, round, amount)
        SELECT id, 'reversal', 2, 5000 FROM support.dispute";
    let why = world.refusal(twice);
    assert!(why.contains("only the decided result"), "{why}");
    let old = "UPDATE support.dispute SET decided_at = now() - interval '31 days'";
    world.set("dispute", old);
    // The owner has made the movement, its event is still to come.
    world.stub.state().dispute.owner = Some(false);
    world.work().await;
    assert_eq!(world.number("SELECT state FROM support.dispute"), "decided");
    let booked = world.stub.state().dispute.booked.clone();
    assert_eq!(booked.len(), 1);
    let movement = booked[&(id, Act::Reversal, 1)];
    let mut context = world.context();
    let module = &world.module;
    module
        .movement_completed(&mut context, mov(3))
        .await
        .unwrap();
    assert_eq!(world.money(), "reversal 1 5000 done f");
    module
        .movement_completed(&mut context, movement)
        .await
        .unwrap();
    world.work().await;
    assert_eq!(world.money(), "reversal 1 5000 done t");
    assert_eq!(world.number("SELECT state FROM support.dispute"), "closed");
    // A new dispute of the same movement does not pay it again.
    let next = world.open(CUSTOMER, 3, 1, "wrong_amount").await.unwrap();
    world.work().await;
    let again = world
        .settle(signed(CLERK_TWO, false, 4), next.dispute_id, "refund", 1)
        .await;
    assert!(again.is_err());
    assert_eq!(world.money(), "reversal 1 5000 done t");
}

// Verifies: SUP-092.
// Example: SUP-092/a.
#[tokio::test]
async fn the_customer_bears_no_more_than_the_cap_and_sees_how_it_was_worked_out() {
    let world = World::new().await;
    {
        let mut state = world.stub.state();
        let movement = &mut state.dispute.movement;
        let paid = movement.created_at;
        movement.reported_at =
            kit_ids::Instant::from_unix_millis(paid.unix_millis() + 86_400_000).ok();
    }
    let id = world.deciding("not_me").await;
    let short = world
        .settle(signed(CLERK, true, 1), id, "reversal", 3999)
        .await;
    refused(
        short,
        &general(GeneralError::InvalidRequest { field: "amount" }),
    );
    let why = world.refusal(
        "UPDATE support.dispute SET state = 'decided', round = 1, result = 'reversal',
             result_amount = 3999, reason_code = 'x', decided_by = 'stf_x',
             decided_second = 'stf_y', step_by = 'x', appeal_window = interval '30 days'",
    );
    assert!(why.contains("23514"), "{why}");
    let decided = world
        .settle(signed(CLERK, true, 2), id, "reversal", 4000)
        .await
        .unwrap();
    let words = format!("{:?}", decided.result_amount);
    assert_eq!(words, format!("{:?}", Some(xaf(4000))));
    let shown = world.number("SELECT count(*) FROM support.case_statement WHERE kind = 'decision'");
    assert_eq!(shown, "1");
}

// Verifies: SUP-065.
// Example: SUP-065/a.
#[tokio::test]
async fn a_credit_is_taken_back_after_a_notice_when_the_dispute_is_refused() {
    let world = World::new().await;
    let id = world.deciding("not_me").await;
    // The credit by rule has been booked by the sweep: the period has passed.
    world.work().await;
    assert_eq!(world.money(), "dispute_credit 0 3000 done t");
    world
        .settle(signed(CLERK, true, 1), id, "refused", 0)
        .await
        .unwrap();
    world.work().await;
    world.work().await;
    assert_eq!(
        world.money(),
        "dispute_credit 0 3000 done t,take_back_credit 0 3000 done t"
    );
    assert_eq!(world.told_of("credit_taken_back"), 1);
    assert_eq!(world.stub.state().dispute.booked.len(), 2);
}

// Verifies: SUP-070, SUP-068, SUP-065.
#[tokio::test]
async fn an_appeal_takes_back_what_it_no_longer_grants_by_a_second_movement() {
    let world = World::new().await;
    let id = world.deciding("twice").await;
    world
        .settle(signed(CLERK, true, 1), id, "reversal", 5000)
        .await
        .unwrap();
    world.work().await;
    assert_eq!(world.money(), "reversal 1 5000 done t");
    let early = "INSERT INTO support.dispute_money (dispute_id, act, round, amount)
        SELECT id, 'take_back_result', 1, 5000 FROM support.dispute";
    let why = world.refusal(early);
    assert!(why.contains("only what an appeal took away"), "{why}");
    let anew = "UPDATE support.case_step SET actor = 'stf_gone'
        WHERE step IN ('decided', 'approved')";
    // Round 2: the other side appeals and nothing is left of the result.
    world.appeal(STRANGER, 2, id).await.unwrap();
    world.set("case_step", anew);
    world
        .settle(signed(CLERK, true, 3), id, "refused", 0)
        .await
        .unwrap();
    let more = "INSERT INTO support.dispute_money (dispute_id, act, round, amount)
        SELECT id, 'take_back_result', 2, 5001 FROM support.dispute";
    let why = world.refusal(more);
    assert!(why.contains("only what an appeal took away"), "{why}");
    world.work().await;
    world.work().await;
    let taken = "reversal 1 5000 done t,take_back_result 2 5000 done t";
    assert_eq!(world.money(), taken);
    assert_eq!(world.told_of("result_taken_back"), 1);
    // Round 3: the customer appeals and gets a part again, by a third movement.
    world.appeal(CUSTOMER, 4, id).await.unwrap();
    world.set("case_step", anew);
    world
        .settle(signed(CLERK, true, 5), id, "reversal", 2000)
        .await
        .unwrap();
    world.work().await;
    assert_eq!(world.money(), format!("{taken},reversal 3 2000 done t"));
    assert_eq!(world.stub.state().dispute.booked.len(), 3);
}
