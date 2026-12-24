// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The register: refusals, the ways of the states, one person once, events.

use kit_contract::{Approval, Caller, Module, Value};
use parties::{PartyApi, PartyEvent, op};
use serde_json::json;

use crate::world::{World, admitted, system, write};

fn number(party: &str, number: &str, verified: bool) -> Value {
    json!({"partyId": party, "identityNumber":
        {"register": "national", "number": number, "verified": verified, "source": "register"}})
}

fn level(party: &str) -> Value {
    json!({"partyId": party, "level": "PARTY_LEVEL_LEVEL2", "reasonCode": "checked"})
}

// Verifies: PTY-004.
#[tokio::test]
async fn a_value_outside_its_format_refuses_the_whole_request() {
    let world = World::new().await;
    let name = json!([{"script": "PARTY_NAME_SCRIPT_LATIN", "given": "Abe"}]);
    let person = "PARTY_KIND_PERSON";
    let cases = [
        (
            json!({"kind": person, "names": name, "dateOfBirth": "2999-01-01"}),
            "date_of_birth",
        ),
        (
            json!({"kind": person, "names": name, "dateOfBirth": "1890-01-01"}),
            "date_of_birth",
        ),
        (
            json!({"kind": person, "names": name, "residenceCountry": "ZZ"}),
            "residence_country",
        ),
        (
            json!({"kind": person, "names": [{"script": "PARTY_NAME_SCRIPT_LATIN",
            "family": "Be"}]}),
            "given",
        ),
        (json!({"kind": person}), "names"),
    ];
    for (body, field) in cases {
        let refused = write!(world, create, system::<op::Create>(), body).unwrap_err();
        assert!(refused.starts_with("WLT-1301"), "{field}: {refused}");
    }
    assert_eq!(world.sql("SELECT count(*) FROM party.party"), "0");
    assert!(world.events.0.lock().unwrap().is_empty());
    // One part is a name.
    let body = json!({"kind": person, "names": [{"script": "PARTY_NAME_SCRIPT_LOCAL",
        "given": "李"}]});
    write!(world, create, system::<op::Create>(), body).unwrap();
}

// Verifies: PTY-005, PTY-008.
#[tokio::test]
async fn states_change_only_by_the_ways_of_the_document() {
    let world = World::new().await;
    let party = world.person("Abe", "Kebede", "1990-04-02").await.unwrap();
    let refused = |answer: Result<String, String>| answer.unwrap_err().starts_with("WLT-1302");
    assert!(refused(world.status(&party, "RESTRICTED", "court").await));
    assert!(refused(world.status(&party, "DECEASED", "death").await));
    assert!(refused(world.status(&party, "ERASED", "gone").await));
    assert_eq!(
        world.status(&party, "ACTIVE", "done").await.unwrap(),
        "active"
    );
    assert!(refused(world.status(&party, "PROSPECT", "back").await));
    world.status(&party, "RESTRICTED", "one").await.unwrap();
    world.status(&party, "RESTRICTED", "one").await.unwrap();
    // Staff need a second person for everything but a restriction.
    let lift = json!({"partyId": party, "state": "PARTY_STATE_ACTIVE", "reasonCode": "lifted",
        "source": "PARTY_RESTRICTION_SOURCE_RISK"});
    let alone = admitted::<op::SetStatus>(Caller::Staff, Module::Support, None).unwrap();
    let denied = write!(world, set_status, alone, lift.clone()).unwrap_err();
    assert!(denied.contains("APPROVAL_REQUIRED"), "{denied}");
    // A reason of another source stays.
    let court = json!({"partyId": party, "state": "PARTY_STATE_RESTRICTED", "reasonCode": "order",
        "source": "PARTY_RESTRICTION_SOURCE_COURT_ORDER"});
    write!(world, set_status, system::<op::SetStatus>(), court).unwrap();
    let two = [Approval::FourEyes, Approval::Reason];
    let both = admitted::<op::SetStatus>(Caller::Staff, Module::Support, Some(&two)).unwrap();
    let after = write!(world, set_status, both, lift).unwrap();
    assert_eq!(after.state.code(), "restricted");
    let still = world.status(&party, "ACTIVE", "nothing").await.unwrap();
    assert_eq!(still, "restricted");
    let changes = |e: &(String, PartyEvent)| matches!(e.1, PartyEvent::StatusChanged(_));
    let told = world
        .events
        .0
        .lock()
        .unwrap()
        .iter()
        .filter(|e| changes(e))
        .count();
    assert_eq!(told, 2);
}

// Verifies: PTY-005.
#[tokio::test]
async fn the_database_holds_the_ways_and_no_role_writes_a_table() {
    let world = World::new().await;
    world.person("Abe", "Kebede", "1990-04-02").await.unwrap();
    let by_role = world.db.psql(
        "people",
        &[
            "SET ROLE party_write",
            "UPDATE party.party SET state = 'active'",
        ],
    );
    assert!(by_role.unwrap_err().contains("42501"));
    for wrong in [
        "UPDATE party.party SET state = 'deceased'",
        "UPDATE party.party SET kind = 'organisation'",
        "DELETE FROM party.party",
    ] {
        let refused = world.forced(wrong).unwrap_err();
        assert!(
            refused.contains("23514") || refused.contains("WC0"),
            "{wrong}: {refused}"
        );
    }
}

// Verifies: PTY-006.
#[tokio::test]
async fn only_onboarding_sets_the_level() {
    let world = World::new().await;
    let party = world.person("Abe", "Kebede", "1990-04-02").await.unwrap();
    assert!(admitted::<op::SetLevel>(Caller::System, Module::Risk, None).is_none());
    assert!(admitted::<op::SetLevel>(Caller::Staff, Module::Support, None).is_none());
    write!(world, set_level, system::<op::SetLevel>(), level(&party)).unwrap();
    write!(world, set_level, system::<op::SetLevel>(), level(&party)).unwrap();
    let count = world.events.0.lock().unwrap().len();
    assert_eq!(count, 2, "created and one change of the level");
}

// Verifies: PTY-002.
// Example: PTY-030/a.
#[tokio::test]
async fn a_number_of_a_register_belongs_to_one_party_also_in_a_race() {
    let world = World::new().await;
    let one = world.person("Abe", "Kebede", "1990-04-02").await.unwrap();
    let two = world.person("Bel", "Tadesse", "1991-05-03").await.unwrap();
    let set = async |party: &str| {
        let body = number(party, "a-123", true);
        write!(
            world,
            set_identity_number,
            system::<op::SetIdentityNumber>(),
            body
        )
    };
    let (first, second) = tokio::join!(set(&one), set(&two));
    let refused: Vec<String> = [first, second]
        .into_iter()
        .filter_map(Result::err)
        .collect();
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].starts_with("WLT-1309"), "{refused:?}");
    assert!(!refused[0].contains("pty_"));
    assert_eq!(world.sql("SELECT count(*) FROM party.identity_number"), "1");
    // Written differently it is the same number; a verified one is not replaced without proof.
    let holder = if set(&one).await.is_ok() { &one } else { &two };
    let body = number(holder, "B9", false);
    let locked = write!(
        world,
        set_identity_number,
        system::<op::SetIdentityNumber>(),
        body
    );
    assert!(locked.unwrap_err().starts_with("WLT-1314"));
}

#[tokio::test]
async fn a_verified_phone_is_held_once_and_later_operations_are_off() {
    let world = World::new().await;
    let one = world.person("Abe", "Kebede", "1990-04-02").await.unwrap();
    let two = world.person("Bel", "Tadesse", "1991-05-03").await.unwrap();
    let phone = |party: &str| {
        json!({"partyId": party, "type": "PARTY_CONTACT_TYPE_PHONE", "value": "+251900000001",
            "method": "PARTY_CONTACT_METHOD_OTP", "primary": true})
    };
    write!(world, add_contact, system::<op::AddContact>(), phone(&one)).unwrap();
    let again = write!(world, add_contact, system::<op::AddContact>(), phone(&two));
    assert!(again.unwrap_err().starts_with("WLT-1307"));
    let body = json!({"partyId": one, "reasonCode": "error"});
    let later = write!(
        world,
        cancel_death,
        crate::world::admitted::<op::CancelDeath>(
            kit_contract::Caller::Staff,
            kit_contract::Module::Support,
            None
        )
        .unwrap(),
        body
    );
    assert!(later.unwrap_err().contains("FEATURE_DISABLED"));
}
