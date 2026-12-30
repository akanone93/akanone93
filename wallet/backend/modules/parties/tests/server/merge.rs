// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Duplicates, merging and death.

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Approval, Caller, Declared, Value};
use parties::{PartyApi, op};
use serde_json::json;

use crate::world::{World, system, write};

/// A member of staff with both approvals; `second` is another person.
fn staff<O: Declared>(second: bool) -> Admitted<O> {
    let operation = O::OPERATION;
    let access = operation.access.iter().find(|a| a.caller == Caller::Staff);
    let two = [Approval::FourEyes, Approval::Permission, Approval::Reason];
    let mut ask = Ask::by(operation, access.unwrap()).showing(&two);
    if second {
        ask = ask.another();
    }
    Admitted::check(&ask.call().unwrap()).unwrap()
}

async fn merge(world: &World, alias: &str, into: &str, second: bool) -> Result<String, String> {
    let body = json!({"aliasId": alias, "survivingId": into, "reasonCode": "same_person"});
    let admitted = staff::<op::Merge>(second);
    write!(world, merge, admitted, body).map(|a| a.state.code().to_owned())
}

async fn level(world: &World, party: &str, level: &str) -> Result<String, String> {
    let body = json!({"partyId": party, "level": format!("PARTY_LEVEL_{level}"),
        "reasonCode": "checked"});
    write!(world, set_level, system::<op::SetLevel>(), body).map(|a| a.party_id.to_string())
}

fn contact(party: &str, kind: &str, value: &str) -> Value {
    json!({"partyId": party, "type": format!("PARTY_CONTACT_TYPE_{kind}"), "value": value,
        "method": "PARTY_CONTACT_METHOD_OTP", "primary": true})
}

async fn add(world: &World, party: &str, kind: &str, value: &str) -> Result<(), String> {
    let body = contact(party, kind, value);
    write!(world, add_contact, system::<op::AddContact>(), body).map(|_| ())
}

async fn twins(world: &World) -> (String, String) {
    let older = world.person("Abe", "Kebede", "1990-04-02").await.unwrap();
    let newer = world.person("Abe", "Kebede", "1990-04-02").await.unwrap();
    for party in [&older, &newer] {
        world.status(party, "ACTIVE", "done").await.unwrap();
    }
    (older, newer)
}

// Verifies: PTY-031, PTY-032.
#[tokio::test]
async fn a_suspected_duplicate_stays_at_level1_until_staff_decide() {
    let world = World::new().await;
    let (older, newer) = twins(&world).await;
    assert_eq!(world.sql("SELECT count(*) FROM party.duplicate_case"), "1");
    level(&world, &newer, "LEVEL1").await.unwrap();
    let refused = level(&world, &newer, "LEVEL2").await.unwrap_err();
    assert!(refused.starts_with("WLT-1310"), "{refused}");
    level(&world, &older, "LEVEL2").await.unwrap();
    let body = json!({"partyA": older, "partyB": newer, "reasonCode": "twins",
        "decision": "PARTY_DUPLICATE_DECISION_DISTINCT"});
    write!(
        world,
        decide_duplicate,
        staff::<op::DecideDuplicate>(false),
        body
    )
    .unwrap();
    level(&world, &newer, "LEVEL2").await.unwrap();
    // A decided case is not merged.
    assert!(
        merge(&world, &newer, &older, false)
            .await
            .unwrap_err()
            .starts_with("WLT-1302")
    );
}

// Verifies: PTY-033, PTY-034, PTY-035.
// Example: PTY-033/a.
// Example: PTY-035/a.
#[tokio::test]
async fn a_merge_needs_two_and_moves_what_identifies_and_keeps_the_history() {
    let world = World::new().await;
    let (older, newer) = twins(&world).await;
    add(&world, &older, "PHONE", "+251900000001").await.unwrap();
    add(&world, &newer, "PHONE", "+251900000002").await.unwrap();
    add(&world, &newer, "EMAIL", "a@example.org").await.unwrap();
    let number = json!({"partyId": newer, "identityNumber": {"register": "national",
        "number": "A123", "verified": true, "source": "register"}});
    let set = system::<op::SetIdentityNumber>();
    write!(world, set_identity_number, set, number).unwrap();

    assert_eq!(
        merge(&world, &newer, &older, false).await.unwrap(),
        "merge_proposed"
    );
    let refused = merge(&world, &newer, &older, false).await.unwrap_err();
    assert!(refused.starts_with("WLT-1311"), "{refused}");
    let (a, b) = tokio::join!(
        merge(&world, &newer, &older, true),
        merge(&world, &newer, &older, true)
    );
    let answers = [a, b];
    assert_eq!(
        answers.iter().filter(|a| a.is_ok()).count(),
        1,
        "{answers:?}"
    );
    let lost = answers.into_iter().find_map(Result::err).unwrap();
    assert!(lost.contains("CHANGED_MEANWHILE"), "{lost}");

    // The second phone is kept but opens nothing; both keep their history.
    let phones = "SELECT string_agg(state, ',' ORDER BY state) FROM party.contact \
        WHERE type = 'phone' AND state IN ('pending', 'verified')";
    assert_eq!(world.sql(phones), "pending,verified");
    let noted = "SELECT count(DISTINCT party_id) FROM party.history WHERE source = 'merge'";
    assert_eq!(world.sql(noted), "2");
    assert_eq!(level(&world, &newer, "LEVEL1").await.unwrap(), older);
    // The alias never returns and cannot be merged again.
    let refused = merge(&world, &older, &newer, false).await.unwrap_err();
    assert!(refused.contains("CHANGED_MEANWHILE"), "{refused}");
    let back = world.db.psql("people", &["DELETE FROM party.alias"]);
    assert!(back.unwrap_err().contains("permission denied"));
    world.status(&newer, "CLOSED", "left").await.unwrap();
    world.erase(&newer).await.unwrap();
    let left = "SELECT count(*) FROM party.party WHERE state = 'erased'";
    assert_eq!(world.sql(left), "2");
}

// Verifies: PTY-034, PTY-007.
#[tokio::test]
async fn a_block_cannot_be_escaped_by_a_merge() {
    let world = World::new().await;
    let (older, newer) = twins(&world).await;
    world.status(&older, "RESTRICTED", "court").await.unwrap();
    merge(&world, &older, &newer, false).await.unwrap();
    assert_eq!(merge(&world, &older, &newer, true).await.unwrap(), "merged");
    let state = "SELECT string_agg(state, ',' ORDER BY state) FROM party.party";
    assert_eq!(world.sql(state), "closed,restricted");
}

// Verifies: PTY-090, PTY-091, PTY-030.
#[tokio::test]
async fn a_death_needs_a_document_and_is_not_undone_by_a_state() {
    let world = World::new().await;
    let party = world.person("Abe", "Kebede", "1990-04-02").await.unwrap();
    world.status(&party, "ACTIVE", "done").await.unwrap();
    let none = json!({"partyId": party, "documentRefs": []});
    let refused = write!(world, report_death, staff::<op::ReportDeath>(false), none).unwrap_err();
    assert!(refused.starts_with("WLT-1319"), "{refused}");
    let seen = json!({"partyId": party, "documentRefs": ["doc-1"]});
    write!(world, report_death, staff::<op::ReportDeath>(false), seen).unwrap();
    assert_eq!(world.sql("SELECT state FROM party.party"), "deceased");
    world.status(&party, "CLOSED", "settled").await.unwrap();
    assert!(world.status(&party, "ACTIVE", "back").await.is_err());
    assert_eq!(world.sql("SELECT state FROM party.party"), "closed");
}

async fn cancel(world: &World, body: &Value, second: bool) -> Result<String, String> {
    let admitted = staff::<op::CancelDeath>(second);
    write!(world, cancel_death, admitted, body.clone()).map(|a| a.state.code().to_owned())
}

// Verifies: PTY-093.
#[tokio::test(flavor = "multi_thread")]
async fn a_death_in_error_is_taken_back_only_by_two_and_stays_restricted() {
    let world = World::new().await;
    let party = world.person("Abe", "Kebede", "1990-04-02").await.unwrap();
    world.status(&party, "ACTIVE", "done").await.unwrap();
    let body = json!({"partyId": party, "reasonCode": "recorded_in_error"});
    assert!(
        cancel(&world, &body, false)
            .await
            .unwrap_err()
            .starts_with("WLT-1302"),
        "alive"
    );
    let seen = json!({"partyId": party, "documentRefs": ["doc-1"]});
    write!(world, report_death, staff::<op::ReportDeath>(false), seen).unwrap();
    assert_eq!(cancel(&world, &body, false).await.unwrap(), "deceased");
    assert!(
        cancel(&world, &body, false).await.is_err(),
        "one person twice"
    );
    assert_eq!(world.sql("SELECT state FROM party.party"), "deceased");
    let direct = world.forced("UPDATE party.party SET state = 'restricted'");
    assert!(direct.is_err(), "no way past the two");
    assert_eq!(cancel(&world, &body, true).await.unwrap(), "restricted");
    let kept = world.status(&party, "ACTIVE", "back").await;
    assert_eq!(kept.unwrap(), "restricted", "only an identity check");
    level(&world, &party, "LEVEL1").await.unwrap();
    assert_eq!(world.sql("SELECT state FROM party.party"), "active");
}
