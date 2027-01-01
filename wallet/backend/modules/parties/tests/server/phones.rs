// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Phone numbers: waiting times, claims, and what neither person gets by them.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use kit_contract::{Approval, Caller, Module, Token, Value};
use kit_ids::PartyId;
use parties::{PartyApi, PartyEvent, PhoneProofs, op};
use serde_json::json;

use crate::world::{World, admitted, system, write};

const FIRST: &str = "+251900000001";
const SECOND: &str = "+251900000002";
/// Changes of the database by hand need a cause.
const CAUSE: &str = "SELECT kit.open_cause('test', sha256('a'), 'config.Test', \
    '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";

struct Good;

impl PhoneProofs for Good {
    fn proves<'a>(
        &'a self,
        _: PartyId,
        _: &'a str,
        _: &'a Token,
    ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
        Box::pin(std::future::ready(true))
    }
}

async fn world() -> World {
    let mut world = World::new().await;
    world.parties = world.parties.clone().with_proofs(Arc::new(Good));
    world
}

async fn person(world: &World, name: &str) -> String {
    let party = world.person(name, "Kebede", "1990-04-02").await.unwrap();
    world.status(&party, "ACTIVE", "done").await.unwrap();
    party
}

fn phone(party: &str, number: &str) -> Value {
    json!({"partyId": party, "type": "PARTY_CONTACT_TYPE_PHONE", "value": number,
        "method": "PARTY_CONTACT_METHOD_OTP", "primary": true})
}

async fn add(world: &World, party: &str, number: &str) -> Result<(), String> {
    write!(
        world,
        add_contact,
        system::<op::AddContact>(),
        phone(party, number)
    )
    .map(|_| ())
}

async fn change(world: &World, party: &str, number: &str) -> Result<String, String> {
    let body = json!({"partyId": party, "newNumber": number, "proof": "p1"});
    let admitted = admitted::<op::ChangePhone>(Caller::System, Module::Identity, None).unwrap();
    write!(world, change_phone, admitted, body).map(|a| a.state.code().to_owned())
}

async fn cancel(world: &World, party: &str) -> Result<(), String> {
    let body = json!({"partyId": party});
    let caller = admitted::<op::CancelPhoneChange>(Caller::System, Module::Identity, None);
    write!(world, cancel_phone_change, caller.unwrap(), body).map(|_| ())
}

async fn claim(world: &World, party: &str, number: &str) -> Result<String, String> {
    let body = json!({"claimantId": party, "number": number, "proof": "p1"});
    let admitted = admitted::<op::ClaimNumber>(Caller::System, Module::Identity, None).unwrap();
    write!(world, claim_number, admitted, body).map(|a| a.state.code().to_owned())
}

async fn confirm(world: &World, holder: &str, claimant: &str, still: bool) -> Result<(), String> {
    let body = json!({"holderId": holder, "claimantId": claimant, "stillHolder": still});
    let admitted = admitted::<op::ConfirmNumber>(Caller::System, Module::Identity, None).unwrap();
    write!(world, confirm_number, admitted, body).map(|_| ())
}

async fn decide(world: &World, holder: &str, claimant: &str) -> Result<String, String> {
    let body = json!({"holderId": holder, "claimantId": claimant,
        "decision": "PARTY_NUMBER_DECISION_TRANSFER", "reasonCode": "checked"});
    let two = [Approval::FourEyes, Approval::Reason];
    let staff = admitted::<op::DecideNumberClaim>(Caller::Staff, Module::Support, Some(&two));
    write!(world, decide_number_claim, staff.unwrap(), body).map(|a| a.state.code().to_owned())
}

async fn level(world: &World, party: &str) {
    let body = json!({"partyId": party, "level": "PARTY_LEVEL_LEVEL1", "reasonCode": "checked"});
    write!(world, set_level, system::<op::SetLevel>(), body).unwrap();
}

async fn upkeep(world: &World) {
    world.parties.upkeep(&mut world.context()).await.unwrap();
}

/// Who holds the verified phones, oldest contact first.
fn holders(world: &World) -> String {
    world.sql(
        "SELECT coalesce(string_agg(replace(party_id::text, '-', ''), ',' ORDER BY verified_at), '') \
         FROM party.contact WHERE type = 'phone' AND state = 'verified'",
    )
}

fn events(world: &World, wanted: fn(&PartyEvent) -> bool) -> usize {
    let all = world.events.0.lock().unwrap();
    all.iter().filter(|(_, event)| wanted(event)).count()
}

/// The database time of a waiting step is moved into the past.
fn age(world: &World, table: &str, column: &str) {
    let off = format!(
        "ALTER TABLE party.{table} DISABLE TRIGGER kit_z_cause, DISABLE TRIGGER kit_changed"
    );
    let guard = if table == "phone_change" {
        "ALTER TABLE party.phone_change DISABLE TRIGGER phone_change_ways".to_owned()
    } else {
        "SELECT 1".to_owned()
    };
    let set = format!(
        "UPDATE party.{table} SET {column} = {column} - interval '40 days'{}",
        if table == "phone_change" {
            ", proof_at = proof_at - interval '40 days'"
        } else {
            ""
        }
    );
    let on = [
        off.replace("DISABLE", "ENABLE ALWAYS"),
        guard.replace("DISABLE", "ENABLE ALWAYS"),
    ];
    let all = [&*off, &guard, &set, &on[0], &on[1]];
    world.db.psql("postgres", &all).unwrap();
}

// Verifies: PTY-024. What nobody proves ends, an address stays, and a proof in time wins over
// the same value that waited for it.
#[tokio::test]
async fn what_nobody_proves_in_time_ends() {
    let world = world().await;
    let party = person(&world, "Abel").await;
    let contact = |kind: &str, value: Value, method: Option<&str>| {
        let mut body = json!({"partyId": party, "type": kind, "primary": true});
        let place = if kind.ends_with("ADDRESS") {
            "address"
        } else {
            "value"
        };
        body[place] = value;
        if let Some(method) = method {
            body["method"] = method.into();
        }
        body
    };
    let email = "PARTY_CONTACT_TYPE_EMAIL";
    let waiting = contact(email, json!("abel@example.com"), None);
    let street = json!({"parts": [{"part": "street", "value": "Road 1"}]});
    let street = contact("PARTY_CONTACT_TYPE_ADDRESS", street, None);
    for body in [&waiting, &street] {
        write!(world, add_contact, system::<op::AddContact>(), body.clone()).unwrap();
    }
    let states = "SELECT string_agg(type || ' ' || state, ',' ORDER BY type, state)
        FROM party.contact";
    let old = |hours: u8| {
        let back = format!("UPDATE party.contact SET added_at = now() - interval '{hours} hours'");
        world
            .db
            .psql("postgres", &["BEGIN", CAUSE, &back, "COMMIT"])
            .unwrap();
    };
    old(23);
    upkeep(&world).await;
    assert_eq!(world.db.ask(states), "address pending,email pending");
    old(25);
    upkeep(&world).await;
    assert_eq!(world.db.ask(states), "address pending,email removed");

    // Asked for again and proven: the proof does not fail at the value that waited.
    write!(
        world,
        add_contact,
        system::<op::AddContact>(),
        waiting.clone()
    )
    .unwrap();
    let proven = contact(
        email,
        json!("abel@example.com"),
        Some("PARTY_CONTACT_METHOD_LINK"),
    );
    write!(world, add_contact, system::<op::AddContact>(), proven).unwrap();
    let now = "address pending,email removed,email removed,email verified";
    assert_eq!(world.db.ask(states), now);
    old(200);
    upkeep(&world).await;
    assert_eq!(
        world.db.ask(states),
        now,
        "a proven contact never ends by time"
    );
}

// Verifies: PTY-024, PTY-025.
// Example: PTY-025/a.
#[tokio::test]
async fn a_change_waits_and_can_be_cancelled_and_then_takes_effect() {
    let world = world().await;
    let party = person(&world, "Abe").await;
    add(&world, &party, FIRST).await.unwrap();
    // A second verified phone would pass by the waiting time.
    assert!(
        add(&world, &party, SECOND)
            .await
            .unwrap_err()
            .starts_with("WLT-1302")
    );
    let without = json!({"partyId": party, "newNumber": SECOND});
    let identity = admitted::<op::ChangePhone>(Caller::System, Module::Identity, None).unwrap();
    let refused = write!(world, change_phone, identity, without.clone()).unwrap_err();
    assert!(refused.starts_with("WLT-1319"), "{refused}");
    // Another customer, and a module that does not act for persons.
    let other = admitted::<op::ChangePhone>(
        Caller::Customer,
        Module::Identity,
        Some(&[Approval::Approve]),
    );
    let body = json!({"partyId": party, "newNumber": SECOND, "proof": "p1"});
    let refused = write!(world, change_phone, other.unwrap(), body.clone()).unwrap_err();
    assert!(refused.starts_with("WLT-1303"), "{refused}");
    let wallets = admitted::<op::ChangePhone>(Caller::System, Module::Wallets, None).unwrap();
    let refused = write!(world, change_phone, wallets, body).unwrap_err();
    assert!(refused.starts_with("WLT-1303"), "{refused}");

    assert_eq!(change(&world, &party, SECOND).await.unwrap(), "cooling_off");
    assert!(
        change(&world, &party, SECOND)
            .await
            .unwrap_err()
            .starts_with("WLT-1308")
    );
    upkeep(&world).await;
    let states = "SELECT string_agg(state, ',' ORDER BY state) FROM party.phone_change";
    assert_eq!(world.sql(states), "cooling_off", "nothing before the time");
    cancel(&world, &party).await.unwrap();
    age(&world, "phone_change", "effective_at");
    upkeep(&world).await;
    assert_eq!(world.sql(states), "cancelled");
    assert!(
        cancel(&world, &party)
            .await
            .unwrap_err()
            .starts_with("WLT-1302")
    );

    change(&world, &party, SECOND).await.unwrap();
    age(&world, "phone_change", "effective_at");
    upkeep(&world).await;
    assert_eq!(world.sql(states), "cancelled,completed");
    let contacts = "SELECT string_agg(state, ',' ORDER BY state) FROM party.contact";
    assert_eq!(world.sql(contacts), "replaced,verified");
    assert_eq!(
        events(&world, |e| matches!(e, PartyEvent::PhoneChangeStarted(_))),
        2
    );
    assert_eq!(
        events(&world, |e| matches!(e, PartyEvent::PhoneChanged(_))),
        1
    );
    // A block is a security event.
    change(&world, &party, FIRST).await.unwrap();
    world.status(&party, "RESTRICTED", "fraud").await.unwrap();
    assert_eq!(world.sql(states), "cancelled,cancelled,completed");
}

// Verifies: PTY-021, PTY-022, PTY-023.
// Example: PTY-023/a.
#[tokio::test]
async fn a_number_passes_only_after_the_holder_the_check_and_staff() {
    let world = world().await;
    let holder = person(&world, "Abe").await;
    let claimant = person(&world, "Sara").await;
    level(&world, &claimant).await;
    add(&world, &holder, FIRST).await.unwrap();
    let refused = add(&world, &claimant, FIRST).await.unwrap_err();
    assert!(refused.starts_with("WLT-1307"), "{refused}");
    assert!(!refused.contains(&holder), "{refused}");
    // A claim followed at once by a recovery: the number stays where it is.
    let holding = holders(&world);
    assert_eq!(
        claim(&world, &claimant, FIRST).await.unwrap(),
        "waiting_holder"
    );
    assert!(
        change(&world, &claimant, FIRST)
            .await
            .unwrap_err()
            .starts_with("WLT-1307")
    );
    assert!(
        decide(&world, &holder, &claimant)
            .await
            .unwrap_err()
            .starts_with("WLT-1302")
    );
    // The claimant cannot answer for the holder.
    assert!(confirm(&world, &claimant, &holder, false).await.is_err());
    assert_eq!(holders(&world), holding);
    assert_eq!(
        events(&world, |e| matches!(e, PartyEvent::NumberClaimed(_))),
        1
    );

    // The holder sleeps. A check from before the claim does not count.
    age(&world, "number_claim", "deadline_at");
    assert!(confirm(&world, &holder, &claimant, true).await.is_err());
    assert!(
        decide(&world, &holder, &claimant)
            .await
            .unwrap_err()
            .starts_with("WLT-1302")
    );
    level(&world, &claimant).await;
    assert_eq!(
        decide(&world, &holder, &claimant).await.unwrap(),
        "transferred"
    );
    assert_eq!(holders(&world).len(), 32);
    assert_ne!(holders(&world), holding);
    assert_eq!(
        events(&world, |e| matches!(e, PartyEvent::PhoneChanged(_))),
        2
    );
}

// Verifies: PTY-022, PTY-023.
#[tokio::test]
async fn a_holder_keeps_the_number_and_an_unchecked_claim_expires() {
    let world = world().await;
    let holder = person(&world, "Abe").await;
    let claimant = person(&world, "Sara").await;
    add(&world, &holder, FIRST).await.unwrap();
    claim(&world, &claimant, FIRST).await.unwrap();
    confirm(&world, &holder, &claimant, true).await.unwrap();
    assert!(decide(&world, &holder, &claimant).await.is_err());
    claim(&world, &claimant, FIRST).await.unwrap();
    confirm(&world, &holder, &claimant, false).await.unwrap();
    age(&world, "number_claim", "deadline_at");
    upkeep(&world).await;
    let states = "SELECT string_agg(state, ',' ORDER BY state) FROM party.number_claim";
    assert_eq!(world.sql(states), "expired,kept");
}

// Verifies: PTY-020, PTY-021.
// Example: PTY-020/a.
#[tokio::test]
async fn of_two_claims_at_once_one_holds_and_one_claims() {
    let world = world().await;
    let first = person(&world, "Abe").await;
    let second = person(&world, "Sara").await;
    let third = person(&world, "Lia").await;
    let (a, b) = tokio::join!(add(&world, &first, FIRST), add(&world, &second, FIRST));
    let refused: Vec<_> = [a, b].into_iter().filter_map(Result::err).collect();
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(refused[0].starts_with("WLT-1307"), "{refused:?}");
    assert_eq!(world.sql("SELECT count(*) FROM party.number_claim"), "1");
    assert!(
        claim(&world, &third, FIRST)
            .await
            .unwrap_err()
            .starts_with("WLT-1307")
    );
    assert!(
        claim(&world, &third, SECOND)
            .await
            .unwrap_err()
            .starts_with("WLT-1302")
    );
    let held = world.sql("SELECT count(*) FROM party.contact WHERE state = 'verified'");
    assert_eq!(held, "1");
}

// Verifies: PTY-020.
#[tokio::test]
async fn the_number_of_a_closed_party_is_free() {
    let world = world().await;
    let first = person(&world, "Abe").await;
    let second = person(&world, "Sara").await;
    add(&world, &first, FIRST).await.unwrap();
    world.status(&first, "CLOSED", "left").await.unwrap();
    add(&world, &second, FIRST).await.unwrap();
    assert_eq!(holders(&world).len(), 32);
}

// Verifies: PTY-005, PTY-023.
#[tokio::test]
async fn the_role_of_the_module_cannot_change_what_stands() {
    let world = world().await;
    let party = person(&world, "Abe").await;
    add(&world, &party, FIRST).await.unwrap();
    change(&world, &party, SECOND).await.unwrap();
    for statement in [
        "UPDATE party.history SET actor = 'x'",
        "DELETE FROM party.history",
        "UPDATE party.phone_change SET effective_at = now()",
        "UPDATE party.number_claim SET state = 'transferred'",
        "UPDATE party.contact SET state = 'removed'",
    ] {
        let done = world.db.psql("people", &[statement]);
        assert!(
            done.unwrap_err().contains("permission denied"),
            "{statement}"
        );
    }
}
