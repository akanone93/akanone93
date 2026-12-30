// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! On USSD a balance is a private page and a vote carries its own PIN.

#![allow(clippy::disallowed_methods, reason = "a test makes its own principal")]

use kit_contract::testing::PERSON;
use kit_contract::{
    Approval, Approved, Assurance, Body, Call, Caller, Channel, Code, Device, Door, Halted, Hash,
    Principal, Session, Strength, UuidText,
};
use kit_ids::{ApprovalId, CellId, DeviceId, Instant, PartyId, SessionId};
use serde_json::{Value, json};

use crate::world::{Done, World};

/// A call of the signed-in person of the samples on USSD.
async fn on_ussd(
    world: &World,
    name: &str,
    approval: Option<Approval>,
    key: u32,
    body: Value,
) -> Done {
    let zeros = Hash::parse(&"0".repeat(64)).unwrap();
    let session = Session::proven(
        SessionId::parse("ses_01jv000000e00800000000000e").unwrap(),
        PartyId::parse(PERSON).unwrap(),
        zeros.clone(),
    );
    let pin = approval.map(|_| {
        Approved::proven(
            ApprovalId::parse("apr_01jv000000e008000000000001").unwrap(),
            Strength::Approve,
            Code::parse("change:group_vote:code").unwrap(),
            zeros,
        )
    });
    let cell = CellId::parse("cel_01jv000000e00800000000000c").unwrap();
    let principal = Principal::person(cell, Channel::Ussd, Caller::Customer, session, pin)
        .unwrap()
        .on_device(Device {
            id: DeviceId::parse("dev_01jv000000e00800000000000d").unwrap(),
            assurance: Assurance::Al3,
        });
    let deadline = Instant::parse("2027-01-01T00:00:00.000Z").unwrap();
    let key = UuidText::parse(&format!("00000000-0000-4000-8000-{key:012}")).unwrap();
    let asked = Call::new(principal, deadline)
        .with_key(key)
        .with_features(["savings", "savings_groups"]);
    match world.call(&asked, name, Body::new(body)).await {
        Ok(body) => Ok(body.into_value()),
        Err(Halted::Refused(refused)) => Err(refused.failure.code().to_string()),
        Err(Halted::Unknown(unknown)) => Err(format!("unknown {}", unknown.code())),
    }
}

// Verifies: SAV-069.
#[tokio::test(flavor = "multi_thread")]
async fn on_ussd_a_balance_and_a_vote_need_the_pin() {
    let world = World::new().await;
    let (goal, _) = world.goal(1, json!({})).await;
    let by_id = json!({"goalId": goal});
    let vote = json!({"voteId": "00000000-0000-4000-8000-000000000077", "yes": true});
    for (name, body) in [("GetGoal", &by_id), ("ListGoals", &json!({}))] {
        let refused = on_ussd(&world, name, None, 2, body.clone()).await;
        assert_eq!(refused.unwrap_err(), "WLT-0012", "{name}");
    }
    let refused = on_ussd(&world, "CastVote", Some(Approval::Approve), 3, vote.clone()).await;
    assert_eq!(refused.unwrap_err(), "WLT-0012");
    // The same without USSD asks for no page of the session.
    assert!(world.me("GetGoal", 4, by_id.clone()).await.is_ok());
    world.module.outside().state().ussd_pin = true;
    let balance = on_ussd(&world, "GetGoal", None, 5, by_id).await;
    assert!(balance.is_ok(), "{balance:?}");
    // With the PIN the vote reaches the group, which knows no such vote.
    let cast = on_ussd(&world, "CastVote", Some(Approval::Approve), 6, vote).await;
    assert_ne!(cast.unwrap_err(), "WLT-0012");
}
