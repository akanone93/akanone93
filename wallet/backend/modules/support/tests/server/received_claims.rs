// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The claim of another institution whose deceived customer paid somebody here.

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Approval, Declared, UuidText};
use kit_ids::PartyId;
use serde_json::json;
use support::{ArrivedMovement, SupportApi, SupportClaim, SupportError, op};

use crate::calls::{invalid, not_found, own};
use crate::disputes::{mov, xaf};
use crate::world::{CLERK, OTHER, Result, World, code, request, write};

impl World {
    /// A payment of another institution that arrived.
    pub(crate) fn arrived(&self, minor: i64) {
        let arrived = ArrivedMovement {
            party: PartyId::parse(OTHER).unwrap(),
            amount: xaf(minor),
            sender: code("BANKXTXT"),
        };
        self.stub.state().dispute.arrived.insert(mov(1), arrived);
    }

    async fn received(share: u8) -> Self {
        let world = Self::new().await;
        world.stub.state().settings.disputes.tricked.receiver_share = share;
        world.arrived(10_001);
        world
    }

    async fn register_claim(&self, key: u8, claimant: &str, minor: i64) -> Result<SupportClaim> {
        let asked = json!({"claimant": claimant, "reference": format!("case-{key}"),
            "movementId": mov(1).to_string(),
            "amount": {"currencyCode": "XAF", "minorUnits": minor.to_string()}});
        let asked = request::<op::RegisterClaim>(&asked);
        write!(self, RegisterClaim, register_claim, CLERK, key, asked).map(|a| a.claim)
    }

    async fn grant(&self, key: u8, claim: &SupportClaim, minor: i64) -> Result<SupportClaim> {
        let ask = Ask::new(op::DecideClaim::OPERATION, CLERK.0).unwrap();
        let ask = ask.showing(&[Approval::FourEyes, Approval::Reason]);
        let key = UuidText::parse(&format!("00000000-0000-4000-8000-0000000000{key:02}"));
        let call = ask.call().unwrap().with_key(key.unwrap());
        let admitted: Admitted<op::DecideClaim> = Admitted::check(&call).unwrap();
        let asked = json!({"claimId": claim.claim_id.as_str(), "reasonCode": "shared",
            "amount": {"currencyCode": "XAF", "minorUnits": minor.to_string()},
            "text": "We have looked at it"});
        let asked = request::<op::DecideClaim>(&asked);
        let mut context = self.context();
        let api = &self.module;
        context
            .transaction_boxed(kit_db::Cause::operation("support.Test"), |tx| {
                let (admitted, asked) = (&admitted, asked.clone());
                Box::pin(async move {
                    let answer = api.decide_claim(tx, admitted, asked).await;
                    answer.map_err(crate::world::Stop::from)
                })
            })
            .await
            .map(|a| a.claim)
            .map_err(crate::world::Stop::refusal)
    }
}

#[tokio::test]
async fn one_person_alone_decides_no_claim() {
    let ask = Ask::new(op::DecideClaim::OPERATION, CLERK.0).unwrap();
    let key = UuidText::parse("00000000-0000-4000-8000-000000000001").unwrap();
    let call = ask.showing(&[]).call().unwrap().with_key(key);
    assert!(Admitted::<op::DecideClaim>::check(&call).is_err());
}

// Verifies: SUP-098.
#[tokio::test]
async fn a_claim_is_a_case_with_a_deadline_paid_once_and_never_above_the_share() {
    let world = World::received(50).await;
    not_found(world.register_claim(1, "OTHERBNK", 10_001).await);
    invalid(world.register_claim(2, "BANKXTXT", 10_002).await, "amount");
    let claim = world.register_claim(3, "BANKXTXT", 10_001).await.unwrap();
    assert_eq!(claim.most, xaf(5_000), "half of what arrived, rounded down");
    let again = world.register_claim(4, "BANKXTXT", 10_001).await;
    own(again, SupportError::DisputeAlreadyOpen);
    let begun = "UPDATE support.incoming_claim SET opened_at = now() - interval '1 hour',
         due_at = now() + interval '9 days'";
    world.set("incoming_claim", begun);
    world.work().await;
    world.work().await;
    let item = |world: &World| {
        let queued = world.stub.state().queued.clone();
        let own = queued.iter().filter(|q| q.0.starts_with("clm:"));
        own.map(|q| q.2.clone()).collect::<Vec<_>>()
    };
    assert_eq!(item(&world), ["claim_received"]);
    let passed = "UPDATE support.incoming_claim SET opened_at = now() - interval '9 days',
         due_at = now() - interval '1 second'";
    world.set("incoming_claim", passed);
    world.work().await;
    assert_eq!(item(&world), ["claim_received", "claim_overdue"]);
    invalid(world.grant(5, &claim, 5_001).await, "amount");
    let by_hand = "UPDATE support.incoming_claim SET granted = 5001, reason_code = 'x',
         statement = 'x', decided_by = 'stf_a', decided_second = 'stf_b', decided_at = now()";
    world.refusal(by_hand);
    let alone = by_hand.replace("5001", "5000").replace("stf_b", "stf_a");
    world.refusal(&alone);
    let done = world.grant(6, &claim, 5_000).await.unwrap();
    assert_eq!(done.granted, Some(xaf(5_000)));
    assert!(world.grant(7, &claim, 4_000).await.is_err(), "decided once");
    world.work().await;
    world.work().await;
    let state = world.stub.state();
    let paid: Vec<_> = state
        .dispute
        .paid_claims
        .values()
        .map(|c| c.amount)
        .collect();
    assert_eq!(paid, [xaf(5_000)]);
    assert_eq!(
        state
            .withdrawn
            .iter()
            .filter(|w| w.starts_with("clm:"))
            .count(),
        1
    );
}

#[tokio::test]
async fn a_place_without_a_share_pays_nothing_and_staff_related_to_the_receiver_do_not_act() {
    let world = World::received(0).await;
    let claim = world.register_claim(1, "BANKXTXT", 10_001).await.unwrap();
    invalid(world.grant(2, &claim, 1).await, "amount");
    world.stub.state().conflicted = Some(true);
    not_found(world.grant(3, &claim, 0).await);
    world.stub.state().conflicted = Some(false);
    world.grant(4, &claim, 0).await.unwrap();
    world.work().await;
    let paid = world.stub.state().dispute.paid_claims.len();
    assert_eq!(paid, 0);
    // After a refusal a better founded claim may come.
    world.register_claim(5, "BANKXTXT", 9_000).await.unwrap();
}
