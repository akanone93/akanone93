// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Linking a customer of the bank, and what an attacker tries.

use kit_contract::testing::{self, Ask};
use kit_contract::{Admitted, Approval, Assurance, Caller, Declared, Wire};
use kit_ids::PartyId;
use onboarding::{
    BankCustomer, Identity, LinkCustomerRequest, LinkCustomerResponse, OnboardingApi, op,
};

use crate::world::{DEVICE, FIRST_STAFF, MINE, PHONE, Phone, World, refused_with};

const OTHER_PHONE: &str = "+999111222555";

fn customer(reference: &str, phone: &str, number: &str) -> BankCustomer {
    BankCustomer {
        reference: reference.to_owned(),
        phone: phone.to_owned(),
        identity: Identity {
            number: number.to_owned(),
            name: "Bank Name".to_owned(),
            date_of_birth: "1980-05-05".to_owned(),
        },
        data_class: "full".to_owned(),
    }
}

async fn world() -> World {
    let world = World::new().await;
    world
        .journey(
            "link",
            "level2",
            &["phone", "terms", "pin", "first_wallet", "done"],
            "ONBOARDING_KIND_LINK_CUSTOMER",
            None,
        )
        .await
        .unwrap();
    world.fake.state().bank = vec![customer("B1", PHONE, "2000000001")];
    world
}

fn request(phone: &str, reference: Option<&str>, proof: &str) -> LinkCustomerRequest {
    let mut written = serde_json::json!({
        "factor": "ONBOARDING_LINK_FACTOR_CARD_PIN", "phone": phone, "factorProof": proof,
    });
    if let Some(reference) = reference {
        written["bankReference"] = serde_json::Value::from(reference);
    }
    LinkCustomerRequest::accept(written).unwrap()
}

async fn link(
    world: &World,
    who: Phone,
    request: LinkCustomerRequest,
) -> Result<LinkCustomerResponse, String> {
    let admitted = world.customer::<op::LinkCustomer>(who);
    let mut context = world.context();
    let done = world
        .module
        .link_customer(&mut context, &admitted, request)
        .await;
    done.map_err(|r| format!("{r:?}"))
}

fn applications(world: &World) -> String {
    world.db.ask("SELECT count(*) FROM onboarding.application")
}

// Verifies: ONB-050, ONB-052.
#[tokio::test]
async fn a_match_with_a_strong_factor_leads_to_the_level_of_the_bank_data() {
    let world = world().await;
    let done = link(&world, MINE, request(PHONE, None, "proof-B1"))
        .await
        .unwrap();
    let id = done.application_id;
    assert_eq!(world.state_of(id), "collecting");
    world
        .submit(MINE, id, "terms", World::data("terms", ""))
        .await
        .unwrap();
    // Nothing is complete without the PIN on the phone.
    assert_eq!(world.state_of(id), "approved");
    world.pin_and_device(id).await;
    assert_eq!(world.state_of(id), "completed");
    let party = world.party(id);
    let state = world.fake.state();
    assert_eq!(state.levels[&party], "level2");
    assert_eq!(state.references, [(party, "B1".to_owned())]);
    drop(state);
    let told = "SELECT count(*) FROM onboarding.kit_outbox \
                WHERE kind = 'onboarding.completed.v1'";
    assert_eq!(world.db.ask(told), "1");
}

// Verifies: ONB-051, ONB-050. Example: ONB-051/a.
#[tokio::test]
async fn every_way_of_not_matching_is_one_refusal_that_tells_nothing() {
    let two = vec![
        customer("B1", PHONE, "2000000001"),
        customer("B2", PHONE, "2000000002"),
    ];
    let one = vec![customer("B1", PHONE, "2000000001")];
    let theirs = vec![customer("B9", OTHER_PHONE, "2000000009")];
    let mut unsupported = one.clone();
    unsupported[0].data_class = "unknown".to_owned();
    let mut refusals = Vec::new();
    for (bank, reference, proof, held) in [
        (two, None, "proof-B1", false),
        (Vec::new(), None, "proof-B1", false),
        // The number at the bank differs.
        (theirs.clone(), Some("B9"), "proof-B9", false),
        // The factor of somebody else, or none that fits.
        (one.clone(), None, "proof-B9", false),
        (unsupported, None, "proof-B1", false),
        // Another party holds this identity already.
        (one, None, "proof-B1", true),
    ] {
        let world = world().await;
        world.fake.state().bank = bank;
        if held {
            let holder = PartyId::parse("pty_01jv000000e00800000000000m").unwrap();
            let mut state = world.fake.state();
            state.holders.insert("2000000001".to_owned(), holder);
        }
        let refused = link(&world, MINE, request(PHONE, reference, proof)).await;
        refusals.push(refused.unwrap_err());
        assert_eq!(applications(&world), "0");
        assert_eq!(
            world.fake.state().factors,
            1,
            "the same calls for every case"
        );
    }
    assert!(refusals[0].contains("LINK_NOT_POSSIBLE"), "{}", refusals[0]);
    assert!(refusals.iter().all(|r| *r == refusals[0]), "{refusals:?}");
}

// Verifies: ONB-050, ONB-051.
#[tokio::test]
async fn one_factor_is_needed_and_guessing_ends() {
    let world = world().await;
    let mut branch = request(PHONE, None, "proof-B1");
    branch.factor = onboarding::OnboardingLinkFactor::Branch;
    refused_with(link(&world, MINE, branch.clone()).await, "NOT_ALLOWED");
    let weak = Phone {
        device: DEVICE,
        level: Assurance::Al1,
        party: None,
    };
    let done = link(&world, weak, request(PHONE, None, "proof-B1")).await;
    refused_with(done, "REMOTE_CHECK_NOT_POSSIBLE");
    // Staff alone are not admitted, and the branch needs two.
    let ask = Ask::new(<op::LinkCustomer as Declared>::OPERATION, Caller::Staff).unwrap();
    let alone = ask
        .showing(&[Approval::Permission, Approval::Reason])
        .call();
    assert!(Admitted::<op::LinkCustomer>::check(&alone.unwrap()).is_err());
    for _ in 0..3 {
        let done = link(&world, MINE, request(PHONE, None, "guess")).await;
        refused_with(done, "LINK_NOT_POSSIBLE");
    }
    let done = link(&world, MINE, request(PHONE, None, "proof-B1")).await;
    refused_with(done, "CHECK_LIMIT");
    assert_eq!(applications(&world), "0");
}

// Verifies: ONB-052.
#[tokio::test]
async fn staff_link_a_customer_at_the_branch_without_a_new_pin() {
    let world = world().await;
    let party = PartyId::parse(testing::PERSON).unwrap();
    world.fake.state().levels.insert(party, "level1".to_owned());
    let request = LinkCustomerRequest::accept(serde_json::json!({
        "factor": "ONBOARDING_LINK_FACTOR_BRANCH", "phone": PHONE,
        "partyId": testing::PERSON, "reasonCode": "at_branch",
    }))
    .unwrap();
    let admitted = world.staff::<op::LinkCustomer>(FIRST_STAFF, true);
    let mut context = world.context();
    let done = world
        .module
        .link_customer(&mut context, &admitted, request)
        .await
        .unwrap();
    assert_eq!(world.state_of(done.application_id), "completed");
    assert_eq!(world.fake.state().levels[&party], "level2");
    assert_eq!(world.fake.state().opened, 0);
}

// Verifies: ONB-052, ARC-055.
#[tokio::test]
async fn a_bank_customer_is_linked_once_and_only_its_party_hears_of_it() {
    let world = world().await;
    let done = link(&world, MINE, request(PHONE, None, "proof-B1"))
        .await
        .unwrap();
    let id = done.application_id;
    world
        .submit(MINE, id, "terms", World::data("terms", ""))
        .await
        .unwrap();
    world.pin_and_device(id).await;
    let me = Phone {
        party: Some(world.party(id)),
        ..MINE
    };
    let again = link(&world, me, request(PHONE, None, "proof-B1"))
        .await
        .unwrap();
    assert_eq!(
        (
            again.application_id,
            again.level.as_ref().map(kit_contract::Code::as_str)
        ),
        (id, Some("level2"))
    );
    let other = Phone {
        party: Some(PartyId::parse("pty_01jv000000e00800000000000m").unwrap()),
        ..MINE
    };
    let done = link(&world, other, request(PHONE, None, "proof-B1")).await;
    refused_with(done, "LINK_NOT_POSSIBLE");
    assert_eq!(applications(&world), "1");
}
