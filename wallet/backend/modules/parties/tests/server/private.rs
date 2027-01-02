// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Contacts of a phone, outside accounts and private texts.

use kit_contract::{Admitted, Caller, Module, Value};
use kit_ids::{Clock, PartyId};
use parties::{PartyApi, Settings, op};

use crate::reading::{json, read, with_phone};
use crate::world::{World, admitted, system, text, write};

fn account(owner: &str, purpose: &str) -> Value {
    json(&format!(
        r#"{{"ownerId":"{owner}","purpose":"{purpose}","accounts":[{{
        "kind":"PARTY_EXTERNAL_ACCOUNT_KIND_BANK_ACCOUNT","name":"Far Away",
        "institutionCode":"net1","number":"123456789012"}}]}}"#
    ))
}

fn put(module: Module) -> Admitted<op::PutExternalAccount> {
    admitted(Caller::System, module, None).unwrap()
}

async fn get_account(world: &World, module: Module, id: &str, purpose: &str) -> Result<(), String> {
    let who = admitted::<op::GetExternalAccount>(Caller::System, module, None).unwrap();
    let body = json(&format!(
        r#"{{"externalAccountId":"{id}","purpose":"{purpose}"}}"#
    ));
    read!(world, get_external_account, who, body).map(|_| ())
}

async fn matched(world: &World, numbers: &[String]) -> Result<usize, String> {
    let who = admitted::<op::MatchContacts>(Caller::Customer, Module::Identity, None).unwrap();
    let body = Value::from_iter([("numbers", Value::from(numbers.to_vec()))]);
    read!(world, match_contacts, who, body).map(|a| a.matches.len())
}

async fn consent(world: &World, in_force: bool) {
    let who = admitted::<op::MatchContacts>(Caller::Customer, Module::Identity, None).unwrap();
    let party = who.principal().party().unwrap();
    // The person of the samples must be a party of this database.
    let insert = format!(
        "INSERT INTO party.party (id, kind, state, level, contact_key, protected_key, \
         key_version, cause_id) VALUES ('{}', 'person', 'prospect', 'level0', \
         decode(repeat('00', 40), 'hex'), decode(repeat('00', 40), 'hex'), 1, \
         kit.current_cause()) ON CONFLICT (id) DO NOTHING",
        uuid::of(party.to_bytes())
    );
    crate::reading::by_hand(world, None, &insert).unwrap();
    world
        .context()
        .transaction(kit_db::Cause::operation("party.Test"), async |tx| {
            world
                .parties
                .note_matching_consent(tx, party, in_force)
                .await
                .unwrap();
            Ok::<_, kit_db::DbError>(())
        })
        .await
        .unwrap();
}

mod uuid {
    pub(super) fn of(bytes: [u8; 16]) -> String {
        format!("{:032x}", u128::from_be_bytes(bytes))
    }
}

// Verifies: PTY-080, PTY-081, PTY-082, PTY-083. Example: PTY-082/a.
#[tokio::test(flavor = "multi_thread")]
async fn contacts_are_matched_with_consent_and_within_the_limits() {
    let settings = Settings {
        contact_match_request_max: 3,
        contact_match_daily_max: 3,
        ..Settings::default()
    };
    let world = World::with(settings, None, 10_000).await;
    let friend = with_phone(&world, "Abebe", "+251911000031").await;
    world.status(&friend, "ACTIVE", "registered").await.unwrap();
    let numbers =
        |last: &[u8]| -> Vec<String> { last.iter().map(|n| format!("+2519110000{n}")).collect() };
    let refused = matched(&world, &numbers(&[31])).await.unwrap_err();
    assert!(refused.contains("WLT-1316"), "{refused}");
    consent(&world, true).await;
    // Not findable and unknown give the same empty answer.
    assert_eq!(matched(&world, &numbers(&[31, 32])).await, Ok(0));
    let body = json(&format!(r#"{{"partyId":"{friend}","findable":true}}"#));
    write!(world, update, system::<op::Update>(), body).unwrap();
    assert_eq!(matched(&world, &numbers(&[31, 32])).await, Ok(1));
    let refused = matched(&world, &numbers(&[33, 34])).await.unwrap_err();
    assert!(refused.contains("WLT-1317"), "{refused}");
    let refused = matched(&world, &numbers(&[31, 32, 33, 34]))
        .await
        .unwrap_err();
    assert!(refused.contains("WLT-1317"), "{refused}");
    let (a, b) = (numbers(&[35]), numbers(&[36]));
    let (a, b) = tokio::join!(matched(&world, &a), matched(&world, &b));
    assert_eq!(u8::from(a.is_ok()) + u8::from(b.is_ok()), 1);
    assert_eq!(world.sql("SELECT count(*) FROM party.match_count"), "3");
    consent(&world, false).await;
    assert!(matched(&world, &numbers(&[31])).await.is_err());
}

// Verifies: CFG-113, PTY-051.
#[tokio::test(flavor = "multi_thread")]
async fn only_a_known_adult_is_findable_without_a_choice_of_their_own() {
    for (on, grown) in [(true, "true"), (false, "false")] {
        let settings = Settings {
            findable_default: on,
            ..Settings::default()
        };
        let world = World::with(settings, None, 10_000).await;
        let found = |party: &str| {
            let id = PartyId::parse(party).unwrap();
            let id = uuid::of(id.to_bytes());
            world.sql(&format!(
                "SELECT findable::text FROM party.party WHERE id = '{id}'"
            ))
        };
        let adult = world.person("Abebe", "Bekele", "1990-04-02").await.unwrap();
        let today = world.clock.now().to_string();
        let child = world.person("Lula", "Bekele", &today[..10]).await.unwrap();
        assert_eq!((&*found(&adult), &*found(&child)), (grown, "false"));
    }
}

// Verifies: PTY-100, PTY-101, PTY-102, PTY-103, PTY-104. Example: PTY-101/a, PTY-102/a.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_storing_module_reads_what_it_stored() {
    let world = World::new().await;
    let owner = world.person("Abebe", "Bekele", "1990-04-02").await.unwrap();
    let refused = write!(
        world,
        put_external_account,
        put(Module::Insights),
        account(&owner, "own_records")
    );
    assert!(refused.unwrap_err().contains("WLT-1312"));
    let body = account(&owner, "own_records");
    let first = write!(
        world,
        put_external_account,
        put(Module::Transfers),
        body.clone()
    )
    .unwrap();
    let again = write!(world, put_external_account, put(Module::Transfers), body).unwrap();
    let id = first.stored[0].external_account_id.to_string();
    assert_eq!(id, again.stored[0].external_account_id.to_string());
    assert_eq!(text(&first.stored[0].display), "•••• 9012");
    assert_eq!(
        world.sql("SELECT count(*) FROM party.external_account"),
        "1"
    );
    get_account(&world, Module::Transfers, &id, "own_records")
        .await
        .unwrap();
    get_account(&world, Module::Movement, &id, "instruction")
        .await
        .unwrap();
    for (module, purpose) in [
        (Module::Payments, "own_records"),
        (Module::Movement, "own_records"),
        (Module::Transfers, "statement"),
    ] {
        let refused = get_account(&world, module, &id, purpose).await.unwrap_err();
        assert!(refused.contains("WLT-1312"), "{module:?}: {refused}");
    }
    let delete = json(&format!(r#"{{"entryIds":["{id}"]}}"#));
    let other = admitted::<op::DeletePrivate>(Caller::System, Module::Payments, None).unwrap();
    let kept = write!(world, delete_private, other, delete).unwrap();
    assert_eq!(kept.deleted_ids.len(), 0);
    world.status(&owner, "CLOSED", "left").await.unwrap();
    world.erase(&owner).await.unwrap();
    let gone = get_account(&world, Module::Transfers, &id, "own_records").await;
    assert!(gone.unwrap_err().contains("WLT-1320"));
}

// Verifies: PTY-106, PTY-107.
#[tokio::test(flavor = "multi_thread")]
async fn a_private_text_is_returned_as_stored_and_to_its_module_alone() {
    let world = World::new().await;
    let owner = world.person("Abebe", "Bekele", "1990-04-02").await.unwrap();
    let note = |line: &str| {
        json(&format!(
            r#"{{"ownerId":"{owner}","purpose":"own_records","notes":[{{
            "kind":"PARTY_NOTE_KIND_LABEL","lines":[{{"text":"{line}"}},{{}},{{"text":"end "}}]}}]}}"#
        ))
    };
    let who = || admitted::<op::PutNote>(Caller::System, Module::Savings, None).unwrap();
    let long = "x".repeat(999);
    let too_long = json(&format!(
        r#"{{"ownerId":"{owner}","purpose":"own_records","notes":[{{
        "kind":"PARTY_NOTE_KIND_LABEL","lines":[{{"text":"{long}"}},{{"text":"{long}"}},
        {{"text":"{long}"}}]}}]}}"#
    ));
    let refused = write!(world, put_note, who(), too_long).unwrap_err();
    assert!(refused.contains("WLT-1301"), "{refused}");
    let made = write!(world, put_note, who(), note("<b>rent</b>")).unwrap();
    let id = made.note_ids[0].to_string();
    let ask = json(&format!(r#"{{"noteId":"{id}","purpose":"own_records"}}"#));
    let reader = |module| admitted::<op::GetNote>(Caller::System, module, None).unwrap();
    let got = read!(world, get_note, reader(Module::Savings), ask.clone()).unwrap();
    let lines: Vec<Option<String>> = got
        .lines
        .iter()
        .map(|l| l.text.as_ref().map(text))
        .collect();
    assert_eq!(
        lines,
        [
            Some("<b>rent</b>".to_owned()),
            None,
            Some("end ".to_owned())
        ]
    );
    let refused = read!(world, get_note, reader(Module::Support), ask.clone()).unwrap_err();
    assert!(refused.contains("WLT-1312"), "{refused}");
    let delete = json(&format!(r#"{{"entryIds":["{id}"]}}"#));
    let by = admitted::<op::DeletePrivate>(Caller::System, Module::Savings, None).unwrap();
    let gone = write!(world, delete_private, by, delete).unwrap();
    assert_eq!(gone.deleted_ids.len(), 1);
    let refused = read!(world, get_note, reader(Module::Savings), ask).unwrap_err();
    assert!(refused.contains("WLT-1320"), "{refused}");
    let forced = crate::reading::as_module(&world, "SELECT count(*) FROM party.note");
    assert!(forced.is_ok());
    let forced = crate::reading::as_module(&world, "DELETE FROM party.note");
    assert!(forced.unwrap_err().contains("permission denied"));
}

// Verifies: PTY-105, PTY-108.
#[tokio::test(flavor = "multi_thread")]
async fn five_hundred_entries_and_a_payment_name_of_the_pack() {
    let settings = Settings {
        payment_script: Some(parties::PartyNameScript::Latin),
        ..Settings::default()
    };
    let world = World::with(settings, None, 10_000).await;
    let body = json(
        r#"{"kind":"PARTY_KIND_PERSON","names":[{"script":"PARTY_NAME_SCRIPT_LOCAL",
        "given":"Abebe"}]}"#,
    );
    let refused = write!(world, create, system::<op::Create>(), body).unwrap_err();
    assert!(refused.contains("WLT-1301"), "{refused}");
    let owner = world.person("Abebe", "Bekele", "1990-04-02").await.unwrap();
    let note = r#"{"kind":"PARTY_NOTE_KIND_LABEL","lines":[{"text":"rent"}]}"#;
    let notes = |count: usize| {
        let all = vec![note; count].join(",");
        json(&format!(
            r#"{{"ownerId":"{owner}","purpose":"own_records","notes":[{all}]}}"#
        ))
    };
    let who = || admitted::<op::PutNote>(Caller::System, Module::Savings, None).unwrap();
    let made = write!(world, put_note, who(), notes(500)).unwrap();
    assert_eq!(made.note_ids.len(), 500);
    assert!(write!(world, put_note, who(), notes(501)).is_err());
}
