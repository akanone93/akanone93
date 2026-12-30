// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What modules and staff read: the state of security and the agents who may confirm.

use identity::{GetSecurityStateRequest, GetSecurityStateResponse, IdentityError as E};
use identity::{IdentityConfirmerState, IdentityMethod, ListConfirmersRequest, op};
use kit_contract::{Caller, Halt, Token};
use kit_ids::PartyId;

use crate::blocking::block;
use crate::phone::trusted;
use crate::world::{PARTY, World, module};

async fn state(world: &World, party: &str) -> Result<GetSecurityStateResponse, Halt<E>> {
    let request = GetSecurityStateRequest {
        party_id: PartyId::parse(party).unwrap(),
    };
    let admitted = module::<op::GetSecurityState>();
    world
        .sign_in
        .get_security_state(&mut world.context(), &admitted, request)
        .await
}

fn refused(answer: Result<GetSecurityStateResponse, Halt<E>>, code: &str) {
    let Err(Halt::Passed(passed)) = answer else {
        panic!("{answer:?}");
    };
    assert_eq!(passed.failure.code().to_string(), code);
}

#[tokio::test]
async fn the_state_names_a_method_only_when_it_is_sure() {
    let world = World::new().await;
    trusted(&world);
    let found = state(&world, PARTY).await.unwrap();
    assert!(found.methods.contains(&IdentityMethod::Pin));
    refused(
        state(&world, "pty_01jv000000e00800000000000f").await,
        "WLT-0002",
    );
    *world.answers.pin_silent.lock().unwrap() = true;
    refused(state(&world, PARTY).await, "WLT-0010");
    *world.answers.pin_silent.lock().unwrap() = false;
    block(&world).await;
    let blocked = state(&world, PARTY).await.unwrap();
    assert_eq!(blocked.methods, Vec::<IdentityMethod>::new());
}

#[tokio::test]
async fn staff_list_the_agents_page_by_page_and_by_state() {
    let world = World::new().await;
    for (end, state, ended) in [
        ("1", "active", "NULL"),
        ("2", "active", "NULL"),
        ("3", "ended", "now()"),
    ] {
        world.write(&format!(
            "INSERT INTO identity.confirmer (party_id, outlet_id, state, ended_at, changed_by,
                 second)
             VALUES ('01920000-0000-7000-8000-00000000000{end}', uuidv7(), '{state}', {ended},
                 uuidv7(), uuidv7())"
        ));
    }
    let admitted = kit_contract::testing::admitted::<op::ListConfirmers>(Caller::Staff).unwrap();
    let ask = async |state, page_token: Option<Token>| {
        let request = ListConfirmersRequest {
            state,
            page_size: Some(1),
            page_token,
        };
        let mut context = world.context();
        world
            .sign_in
            .list_confirmers(&mut context, &admitted, request)
            .await
            .unwrap()
    };
    let active = Some(IdentityConfirmerState::Active);
    let first = ask(active, None).await;
    let second = ask(active, first.next_page_token.clone()).await;
    assert_ne!(first.confirmers[0].party_id, second.confirmers[0].party_id);
    assert!(second.next_page_token.is_none());
    let ended = ask(Some(IdentityConfirmerState::Ended), None).await;
    assert!(ended.confirmers[0].ended_at.is_some());
}
