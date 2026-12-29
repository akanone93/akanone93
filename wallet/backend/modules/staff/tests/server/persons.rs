// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Persons and keys: who may give what to whom, refusals first.

use kit_contract::{Code, PersonalText, Token};
use kit_ids::{Clock as _, CredentialId, StaffId};
use proofs::{Effect, Hash, Object, StaffContent, StaffKind, Value, Word};
use staff::{
    ActivatePersonRequest, AddKeyRequest, Attested, DirectoryReport, EndKeyRequest,
    GetPersonRequest, InvitePersonRequest, ListPeopleRequest, ResumePersonRequest, StaffApi,
    StaffGroup, StaffKeyKind, StaffKeyRegistration, StaffPerson, StaffPersonState, op,
};

use crate::sessions::sign_in;
use crate::world::{Key, MODEL, PARTY, PORTAL, Person, World, base64, change, url, why};

pub(crate) fn invitation(directory: &str) -> InvitePersonRequest {
    let text = |value: &str| PersonalText::new(value.to_owned());
    InvitePersonRequest {
        name: text("Sample Person"),
        work_email: text("person@wallet.example"),
        work_phone: text("+10000000000"),
        unit: Code::parse("finance").unwrap(),
        place: Code::parse("head_office").unwrap(),
        group: StaffGroup::Cell,
        directory_ref: Some(Code::parse(directory).unwrap()),
        party_id: None,
    }
}

pub(crate) async fn invite(world: &World, a: &Person, b: &Person, directory: &str) -> StaffPerson {
    let by = world.by::<op::InvitePerson>(a.id, Some(b.id));
    let done = change!(world, invite_person, by, invitation(directory));
    done.unwrap().person
}

/// What the browser and the maker's certificate give for a new key of this person.
fn registration(
    world: &World,
    key: &Key,
    (person, etag): (StaffId, &str),
    model: &str,
) -> StaffKeyRegistration {
    let challenge = Hash::of(format!("wallet staff key 1\0{person}\0{etag}").as_bytes());
    let client = format!(
        r#"{{"type":"webauthn.create","challenge":"{}","origin":"{PORTAL}","crossOrigin":false}}"#,
        url(challenge.as_bytes())
    );
    let length = u16::try_from(key.id.len()).unwrap().to_be_bytes();
    let party = Hash::of(PARTY.as_bytes());
    let data = [
        party.as_bytes().as_slice(),
        &[0x45, 0, 0, 0, 1],
        &[0; 16],
        &length,
        &key.id,
    ]
    .concat();
    let statement = [key.public().as_slice(), model.as_bytes()].concat();
    world.parts.attested.lock().unwrap().insert(
        statement.clone(),
        Attested {
            authenticator_data: data,
            public_key: key.public(),
            model: model.to_owned(),
        },
    );
    StaffKeyRegistration {
        credential_id: base64(&key.id),
        public_key: base64(&key.public()),
        attestation_object: base64(&statement),
        client_data_json: base64(client.as_bytes()),
        kind: StaffKeyKind::SecurityKey,
    }
}

pub(crate) fn activation(
    world: &World,
    person: &StaffPerson,
    keys: &[Key],
) -> ActivatePersonRequest {
    let etag = person.etag.as_str();
    ActivatePersonRequest {
        person_id: person.id,
        etag: person.etag.clone(),
        keys: keys
            .iter()
            .map(|key| registration(world, key, (person.id, etag), MODEL))
            .collect(),
        present_with_document: true,
    }
}

pub(crate) async fn activate(
    world: &World,
    a: &Person,
    b: &Person,
    request: ActivatePersonRequest,
) -> Result<(), String> {
    let by = world.by::<op::ActivatePerson>(a.id, Some(b.id));
    let done = change!(world, activate_person, by, request);
    done.map(|_| ()).map_err(|error| format!("{error:?}"))
}

async fn open_world() -> (World, Person, Person) {
    let world = World::new().await;
    let (a, b) = (world.person("a"), world.person("b"));
    world.without_computers(1, &[]);
    (world, a, b)
}

const PEOPLE: &str = "SELECT count(*) FROM staff.person \
                      WHERE directory_ref NOT IN ('editor', 'approver')";
const KEYS: &str = "SELECT count(*) FROM staff.credential AS c \
                    JOIN staff.person AS p ON p.id = c.person_id \
                    WHERE p.directory_ref NOT IN ('editor', 'approver')";

// Verifies: STF-010, STF-014.
#[tokio::test]
async fn a_person_becomes_active_only_with_two_new_keys_shown_in_presence() {
    let (world, a, b) = open_world().await;
    let person = invite(&world, &a, &b, "c").await;
    assert_eq!(person.state, StaffPersonState::Invited);
    assert_eq!(person.group, StaffGroup::Cell);
    let keys = [Key::new("c-1"), Key::new("c-2")];
    assert!(sign_in(&world, &keys[0]).await.is_err());

    let one = activation(&world, &person, &keys[..1]);
    assert!(
        activate(&world, &a, &b, one)
            .await
            .unwrap_err()
            .contains("TWO_KEYS_NEEDED")
    );
    let mut absent = activation(&world, &person, &keys);
    absent.present_with_document = false;
    assert!(activate(&world, &a, &b, absent).await.is_err());
    let twice = [Key::new("d-1"), Key::new("d-1")];
    let twice = activation(&world, &person, &twice);
    assert!(
        activate(&world, &a, &b, twice)
            .await
            .unwrap_err()
            .contains("KEY_NOT_ACCEPTED")
    );
    // A key of somebody who is active already.
    let mut taken = activation(&world, &person, &keys);
    taken.keys[1] = registration(&world, &a.keys[0], (person.id, "1"), MODEL);
    assert!(
        activate(&world, &a, &b, taken)
            .await
            .unwrap_err()
            .contains("KEY_NOT_ACCEPTED")
    );
    // A model that is not permitted, a registration made for another person, and no proof of
    // the maker.
    let mut model = activation(&world, &person, &keys);
    model.keys[1] = registration(&world, &keys[1], (person.id, "1"), "model-three");
    let mut moved = activation(&world, &person, &keys);
    moved.keys[1] = registration(&world, &keys[1], (a.id, "1"), MODEL);
    let mut unproven = activation(&world, &person, &keys);
    unproven.keys[1].attestation_object = base64(b"nothing");
    for request in [model, moved, unproven] {
        let refused = activate(&world, &a, &b, request).await.unwrap_err();
        assert!(refused.contains("KEY_NOT_ACCEPTED"), "{refused}");
    }
    assert_eq!(world.db.ask(KEYS), "4");

    let request = activation(&world, &person, &keys);
    activate(&world, &a, &b, request).await.unwrap();
    assert_eq!(world.db.ask(KEYS), "6");
    assert_eq!(
        sign_in(&world, &keys[1]).await.unwrap().person_id,
        person.id
    );

    let listed = world
        .module
        .list_people(
            &mut world.context(),
            &world.by::<op::ListPeople>(a.id, None),
            ListPeopleRequest {
                unit: None,
                state: None,
                page_size: Some(2),
                page_token: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(listed.people.len(), 2);
    assert!(listed.next_page_token.is_some());
    let got = world
        .module
        .get_person(
            &mut world.context(),
            &world.by::<op::GetPerson>(a.id, None),
            GetPersonRequest {
                person_id: person.id,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (got.keys.len(), got.person.state),
        (2, StaffPersonState::Active)
    );
    assert!(!format!("{got:?}").contains("Sample Person"));
}

/// The signature of a key of the person over the further key.
fn own_signature(
    world: &World,
    own: &Key,
    person: StaffId,
    etag: &str,
    new: &Key,
) -> staff::StaffSignature {
    let mut entry = Object::new();
    let words = [
        ("credential", base64(&new.id).as_str().to_owned()),
        ("key", base64(&new.public()).as_str().to_owned()),
        ("person", person.to_string()),
    ];
    for (name, value) in words {
        entry.put(name, Value::Text(value)).unwrap();
    }
    let day = 24 * 60 * 60 * 1000;
    let now = u64::try_from(world.clock.now().unix_millis()).unwrap();
    let at = |millis| proofs::Instant::from_millis(millis).unwrap();
    own.approve(&StaffContent {
        kind: StaffKind::Access,
        op: Word::read("staff.AddKey").unwrap(),
        reference: Word::read(&format!("{person}:{etag}")).unwrap(),
        digest: Hash::of(entry.write().as_bytes()),
        effect: Effect::Neutral,
        amount: None,
        currency: None,
        to: None,
        not_before: at(now - now % day),
        expires: at(now - now % day + day),
    })
}

// Verifies: STF-011.
// Example: STF-011/a.
#[tokio::test]
async fn nobody_gets_a_further_key_without_a_signature_of_an_own_key() {
    let (world, a, b) = open_world().await;
    let c = world.person("c");
    let new = Key::new("c-3");
    let version = |world: &World| {
        world
            .db
            .ask("SELECT version FROM staff.person WHERE directory_ref = 'c'")
    };
    let etag = version(&world);
    let request = |signer: &Key, person: &Person| AddKeyRequest {
        person_id: person.id,
        key: registration(&world, &new, (person.id, &etag), MODEL),
        person_signature: own_signature(&world, signer, person.id, &etag, &new),
    };
    // Two access administrators, with their own keys.
    for signer in [&a.keys[0], &b.keys[0]] {
        let by = world.by::<op::AddKey>(a.id, Some(b.id));
        let refused = why(change!(world, add_key, by, request(signer, &c)));
        assert!(refused.contains("KEY_NOT_ACCEPTED"), "{refused}");
    }
    // A signature of the person over another new key.
    let mut other = request(&c.keys[0], &c);
    other.person_signature = own_signature(&world, &c.keys[0], c.id, &etag, &Key::new("x"));
    let by = world.by::<op::AddKey>(a.id, Some(b.id));
    assert!(why(change!(world, add_key, by, other)).contains("KEY_NOT_ACCEPTED"));
    assert_eq!(world.db.ask(KEYS), "6");

    let signed = request(&c.keys[0], &c);
    let by = world.by::<op::AddKey>(c.id, Some(a.id));
    change!(world, add_key, by, signed.clone()).unwrap();
    assert_eq!(world.db.ask(KEYS), "7");
    // The same registration and signature again, as a new request.
    let by = world.by::<op::AddKey>(c.id, Some(a.id));
    assert!(change!(world, add_key, by, signed).is_err());
    assert_eq!(world.db.ask(KEYS), "7");
}

// Verifies: STF-010.
#[tokio::test]
async fn a_request_repeated_with_its_key_has_one_effect_and_keeps_no_name_in_the_clear() {
    let (world, a, b) = open_world().await;
    let by = std::sync::Arc::new(world.by::<op::InvitePerson>(a.id, Some(b.id)));
    let mut answers = Vec::new();
    for directory in ["c", "c", "d"] {
        let module = world.module.clone();
        let by = std::sync::Arc::clone(&by);
        let done = world
            .context()
            .transaction_boxed(World::cause(), move |tx| {
                let (module, by) = (module.clone(), std::sync::Arc::clone(&by));
                Box::pin(async move {
                    let answer = module.invite_person(tx, &by, invitation(directory)).await;
                    answer.map_err(crate::world::Failed::Refused)
                })
            })
            .await;
        answers.push(
            done.map(|done| done.person.id)
                .map_err(|e| format!("{e:?}")),
        );
    }
    assert_eq!(answers[0], answers[1]);
    assert!(
        answers[2].as_ref().unwrap_err().contains("WLT-0007"),
        "{:?}",
        answers[2]
    );
    let kept = "SELECT count(*) FROM staff.request WHERE position('Sample'::bytea in answer) > 0";
    assert_eq!(world.db.ask(kept), "0");
    assert_eq!(world.db.ask(PEOPLE), "3");
}

// Verifies: STF-011.
#[tokio::test]
async fn an_active_person_keeps_two_keys() {
    let (world, a, b) = open_world().await;
    let c = world.person("c");
    let session = sign_in(&world, &c.keys[0]).await.unwrap();
    let request = EndKeyRequest {
        key_id: session.key_id,
        reason_code: Code::parse("lost").unwrap(),
    };
    let refused = why(change!(
        world,
        end_key,
        world.by::<op::EndKey>(a.id, None),
        request
    ));
    assert!(refused.contains("TWO_KEYS_NEEDED"), "{refused}");
    let unknown = EndKeyRequest {
        key_id: CredentialId::new(&*world.clock, &kit_ids::SeededRandom::new(7)),
        reason_code: Code::parse("lost").unwrap(),
    };
    assert!(change!(world, end_key, world.by::<op::EndKey>(b.id, None), unknown).is_err());
}

// Verifies: STF-012, STF-013.
// Example: STF-012/a.
#[tokio::test]
async fn the_directory_takes_away_at_once_and_only_proposes() {
    let (world, ..) = open_world().await;
    let c = world.person("c");
    sign_in(&world, &c.keys[0]).await.unwrap();
    let code = |text: &str| Code::parse(text).unwrap();
    *world.parts.reports.lock().unwrap() = vec![
        DirectoryReport::Left(code("c")),
        DirectoryReport::NewPerson(code("new")),
        DirectoryReport::NewRole(code("role")),
    ];
    let state = "SELECT state FROM staff.person WHERE directory_ref = 'c'";
    world.without_computers(2, &[("staff.directorySource", "off")]);
    world
        .module
        .follow_directory(&mut world.context())
        .await
        .unwrap();
    assert_eq!(world.db.ask(state), "active");
    world.without_computers(3, &[]);
    for _ in 0..2 {
        world
            .module
            .follow_directory(&mut world.context())
            .await
            .unwrap();
    }
    assert_eq!(world.db.ask(state), "left");
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM staff.session WHERE ended_at IS NULL"),
        "0"
    );
    assert!(sign_in(&world, &c.keys[1]).await.is_err());
    assert_eq!(world.db.ask("SELECT count(*) FROM staff.proposal"), "2");
    assert_eq!(world.db.ask(PEOPLE), "3");
}

// Verifies: STF-010.
#[tokio::test]
async fn a_return_needs_two_others_and_the_present_version() {
    let (world, a, b) = open_world().await;
    let c = world.person("c");
    world.arrange("UPDATE staff.person SET state = 'suspended' WHERE directory_ref = 'c'");
    let resume = |etag: &str| ResumePersonRequest {
        person_id: c.id,
        etag: Token::parse(etag).unwrap(),
    };
    let own = world.by::<op::ResumePerson>(c.id, Some(a.id));
    assert!(why(change!(world, resume_person, own, resume("3"))).contains("SAME_PERSON"));
    let old = world.by::<op::ResumePerson>(a.id, Some(b.id));
    assert!(change!(world, resume_person, old, resume("2")).is_err());
    let by = world.by::<op::ResumePerson>(a.id, Some(b.id));
    change!(world, resume_person, by, resume("3")).unwrap();
}
