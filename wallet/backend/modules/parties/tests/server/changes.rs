// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Changing data and its history.

use kit_contract::{Approval, Caller, Module, Value};
use parties::{PartyApi, op};

use crate::reading::{json, read, with_phone};
use crate::world::{World, admitted, system, text, write};

fn update(party: &str, rest: &str) -> Value {
    json(&format!(r#"{{"partyId":"{party}",{rest}}}"#))
}

const STAFF: (Caller, Module) = (Caller::Staff, Module::Support);

// Verifies: PTY-050, PTY-051. Example: PTY-050/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_verified_field_changes_only_with_two_persons_and_evidence() {
    let world = World::new().await;
    let party = with_phone(&world, "Abebe", "+251911000011").await;
    world.status(&party, "ACTIVE", "registered").await.unwrap();
    let level = json(&format!(
        r#"{{"partyId":"{party}","level":"PARTY_LEVEL_LEVEL2","reasonCode":"checked"}}"#
    ));
    write!(world, set_level, system::<op::SetLevel>(), level).unwrap();
    let born = r#""dateOfBirth":"1991-01-01""#;
    let history = "SELECT count(*) FROM party.history WHERE field = 'date_of_birth'";
    let mut mine = admitted::<op::Update>(Caller::Customer, Module::Identity, None).unwrap();
    let refused = write!(world, update, mine, update(&party, born)).unwrap_err();
    // The customer of the samples is another party.
    assert!(refused.contains("WLT-1300"), "{refused}");
    let one = [Approval::Permission, Approval::Reason];
    mine = admitted(STAFF.0, STAFF.1, Some(&one)).unwrap();
    let body = update(&party, &format!(r#"{born},"evidence":["doc-1"]"#));
    let refused = write!(world, update, mine, body.clone()).unwrap_err();
    assert!(refused.contains("WLT-0012"), "{refused}");
    assert_eq!(world.sql(history), "0");
    let two = [Approval::Permission, Approval::FourEyes, Approval::Reason];
    let both = || admitted::<op::Update>(STAFF.0, STAFF.1, Some(&two)).unwrap();
    let refused = write!(world, update, both(), update(&party, born)).unwrap_err();
    assert!(refused.contains("WLT-1319"), "{refused}");
    let done = write!(world, update, both(), body).unwrap();
    assert_eq!(done.changed_fields.len(), 1);
    assert_eq!(world.sql(history), "1");
    let stale = update(&party, r#""etag":"v1","language":"am""#);
    let refused = write!(world, update, system::<op::Update>(), stale).unwrap_err();
    assert!(refused.contains("WLT-0006"), "{refused}");
    let other = admitted::<op::Update>(Caller::System, Module::Insights, None).unwrap();
    let refused = write!(world, update, other, update(&party, r#""findable":true"#));
    assert!(refused.unwrap_err().contains("WLT-1303"));
}

// Verifies: PTY-052, PTY-054.
#[tokio::test(flavor = "multi_thread")]
async fn the_history_shows_no_old_value_in_full() {
    let world = World::new().await;
    let party = world.person("Abebe", "Bekele", "1990-04-02").await.unwrap();
    let names = r#""names":[{"script":"PARTY_NAME_SCRIPT_LATIN","given":"Kebede"}],
        "preferredName":"Kebe","dateOfBirth":"1991-01-01","language":"am""#;
    let done = write!(world, update, system::<op::Update>(), {
        update(
            &party,
            &format!(r#"{names},"evidence":["register-answer-7"]"#),
        )
    })
    .unwrap();
    assert_eq!(done.changed_fields.len(), 4);
    let told = format!("{:?}", world.events.0.lock().unwrap().last().unwrap().1);
    assert!(told.contains("Changed") && !told.contains("Kebede") && !told.contains("1991"));
    let staff = admitted::<op::GetHistory>(Caller::Staff, Module::Support, None).unwrap();
    let body = update(&party, r#""pageSize":50"#);
    let entries = read!(world, get_history, staff, body).unwrap().entries;
    let old: Vec<String> = entries
        .iter()
        .filter_map(|e| e.old_value.as_ref().map(text))
        .collect();
    assert!(old.contains(&"Ab• Be•".to_owned()), "{old:?}");
    assert!(
        old.iter()
            .all(|o| !o.contains("1990") && !o.contains("Abebe"))
    );
    let stored = "SELECT count(*) FROM party.history WHERE \
                  position(convert_to('Abebe', 'UTF8') IN old_value) > 0";
    assert_eq!(world.sql(stored), "0");
    for statement in [
        "UPDATE party.history SET source = 'x'",
        "DELETE FROM party.history",
        "UPDATE party.party SET state = 'active'",
    ] {
        let refused = crate::reading::as_module(&world, statement).unwrap_err();
        assert!(
            refused.contains("permission denied"),
            "{statement}: {refused}"
        );
    }
}
