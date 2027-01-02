// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The claim on a receiver who had spent what a reversal took back.

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Approval, Declared, UuidText};
use kit_ids::MovementId;
use serde_json::json;
use support::{SupportApi, SupportReceiverClaim, op};

use crate::calls::{invalid, not_found};
use crate::disputes::{mov, xaf};
use crate::world::{CLERK, Result, World, request};

impl World {
    async fn owes(&self, reversal: MovementId, original: MovementId, minor: i64) {
        let mut context = self.context();
        let told = self
            .module
            .receiver_owes(&mut context, reversal, original, xaf(minor));
        told.await.unwrap();
    }

    async fn close(
        &self,
        key: u8,
        result: &str,
        paid_by: Option<MovementId>,
    ) -> Result<SupportReceiverClaim> {
        let ask = Ask::new(op::CloseReceiverClaim::OPERATION, CLERK.0).unwrap();
        let ask = ask.showing(&[Approval::FourEyes, Approval::Reason]);
        let key = UuidText::parse(&format!("00000000-0000-4000-8000-0000000000{key:02}"));
        let call = ask.call().unwrap().with_key(key.unwrap());
        let admitted: Admitted<op::CloseReceiverClaim> = Admitted::check(&call).unwrap();
        let mut asked = json!({"movementId": mov(1).to_string(), "resultCode": result,
            "text": "We have looked at it"});
        if let (Some(paid), Some(fields)) = (paid_by, asked.as_object_mut()) {
            fields.insert("paidBy".to_owned(), paid.to_string().into());
        }
        let asked = request::<op::CloseReceiverClaim>(&asked);
        let mut context = self.context();
        let api = &self.module;
        context
            .transaction_boxed(kit_db::Cause::operation("support.Test"), |tx| {
                let (admitted, asked) = (&admitted, asked.clone());
                Box::pin(async move {
                    let answer = api.close_receiver_claim(tx, admitted, asked).await;
                    answer.map_err(crate::world::Stop::from)
                })
            })
            .await
            .map(|answer| answer.claim)
            .map_err(crate::world::Stop::refusal)
    }
}

// Verifies: MOV-043 (I, S).
#[tokio::test]
async fn the_rest_of_a_reversal_is_one_case_that_two_of_the_staff_end() {
    let world = World::new().await;
    not_found(world.close(1, "given_up", None).await);
    world.owes(mov(1), mov(3), 2_500).await;
    // The event comes again, also with another reversal of the same payment.
    world.owes(mov(1), mov(3), 2_500).await;
    world.owes(mov(4), mov(3), 2_500).await;
    world.work().await;
    world.work().await;
    let queued = |world: &World| {
        let state = world.stub.state();
        let own = |id: &str| id.starts_with("owe:");
        (
            state.queued.iter().filter(|item| own(&item.0)).count(),
            state.withdrawn.iter().filter(|item| own(item)).count(),
        )
    };
    assert_eq!(queued(&world), (1, 0));

    invalid(world.close(2, "forgotten", None).await, "resultCode");
    invalid(world.close(3, "repaid", None).await, "paidBy");
    invalid(world.close(4, "given_up", Some(mov(5))).await, "paidBy");
    // The reversal and the payment itself settle nothing, and neither does less money.
    for (key, own) in [(5, mov(1)), (6, mov(3))] {
        invalid(world.close(key, "repaid", Some(own)).await, "paidBy");
    }
    world.stub.state().dispute.movement.amount = xaf(2_499);
    invalid(world.close(7, "repaid", Some(mov(5))).await, "paidBy");

    for by_hand in [
        "UPDATE support.receiver_claim SET amount = 1",
        "UPDATE support.receiver_claim SET result_code = 'repaid', statement = 'x',
             closed_by = 'stf_a', closed_second = 'stf_b', closed_at = now()",
        "UPDATE support.receiver_claim SET result_code = 'given_up', statement = 'x',
             closed_by = 'stf_a', closed_second = 'stf_a', closed_at = now()",
        "DELETE FROM support.receiver_claim",
    ] {
        world.refusal(by_hand);
    }

    let done = world.close(8, "given_up", None).await.unwrap();
    assert_eq!((done.amount, done.original_id), (xaf(2_500), mov(3)));
    assert!(
        world.close(9, "given_up", None).await.is_err(),
        "ended once"
    );
    world.refusal("UPDATE support.receiver_claim SET result_code = NULL");
    world.work().await;
    world.work().await;
    assert_eq!(queued(&world), (1, 1));
}
