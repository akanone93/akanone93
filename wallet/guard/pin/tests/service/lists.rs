// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `ApplyEntries`: the ceremony, staff keys, settings and stop orders, and what they change.

use proofs::{
    Hash, LiftProof, PinPurpose, Restrict, Restriction, Scope, ServiceLevel, StaffKind, Stop,
    StopAction, UnprovenLift, Word as _,
};
use wallet_pin::{CheckPin, GivenProof, List, ListChange, ListEntry, PinError};

use crate::staff::{ADMINISTER, CONFIRM, LIFT, SETTINGS, Staff};
use crate::world::{PINS, Phone, World, party, w};

const PIN: &str = PINS[0];
const WRONG: &str = PINS[1];

async fn apply(world: &World, entry: ListEntry) -> Result<u32, PinError> {
    world.service.apply_entries(&[entry]).await
}

// Verifies: IDN-016.
#[tokio::test(flavor = "multi_thread")]
async fn the_first_keys_come_only_from_a_list_of_two_custodians() {
    let world = World::new().await;
    let staff: Vec<Staff> = (1..=4).map(Staff::new).collect();
    let refused = Err(PinError::ProofInvalid);

    let own = world.key_entry(&staff[0], &[ADMINISTER], &[(&staff[0], true)]);
    assert_eq!(apply(&world, own).await, refused);
    let pair = [(&staff[0], false), (&staff[1], true)];
    let pair = world.key_entry(&staff[2], &[ADMINISTER], &pair);
    assert_eq!(apply(&world, pair).await, refused);

    let mut one = world.key_list(1, None, &staff);
    one.co_signed = one.content.clone();
    assert_eq!(apply(&world, one).await, refused);
    let few = world.key_list(1, None, &staff[..3]);
    assert_eq!(apply(&world, few).await, refused);
    let late = world.key_list(2, Some(Hash::of(b"nothing")), &staff);
    assert_eq!(apply(&world, late).await, refused);

    let first = world.key_list(1, None, &staff);
    assert_eq!(apply(&world, first).await, Ok(1));
    let keys = "SELECT count(*) FROM pin.staff_key WHERE rights = '{wallet.staff.administer}'";
    assert_eq!(world.db.count(keys).await, 4);
    let wrong_before = world.key_list(2, Some(Hash::of(b"nothing")), &staff);
    assert_eq!(apply(&world, wrong_before).await, refused);
    let row = "SELECT payload_hash FROM pin.staff_list";
    let row = world.db.owner.query_one(row, &[]).await.unwrap();
    let hash: [u8; 32] = row.get::<_, &[u8]>(0).try_into().unwrap();
    let next: Vec<Staff> = (5..=8).map(Staff::new).collect();
    let next = world.key_list(2, Some(Hash::from(hash)), &next);
    assert_eq!(apply(&world, next).await, Ok(1));
}

// Verifies: IDN-016.
#[tokio::test(flavor = "multi_thread")]
async fn a_setting_needs_two_who_may_and_stays_within_the_bounds_of_the_program() {
    let world = World::new().await;
    let (person, phone) = (party(1), Phone::new(1));
    world.register(&person, &phone, PIN).await;
    let admins = world.ceremony().await;
    let one = world.staff(11, &[SETTINGS], &admins).await;
    let two = world.staff(12, &[SETTINGS], &admins).await;
    let refused = Err(PinError::ProofInvalid);
    let name = "identity.pinMaxAttempts";
    let both = [(&one, false), (&two, false)];

    let administrators = [(&admins[0], false), (&admins[1], true)];
    let answer = world.setting((name, 1, &["3"]), &administrators).await;
    assert_eq!(
        answer, refused,
        "the list of the ceremony gives no other right"
    );
    let alone = world.setting((name, 1, &["3"]), &both[..1]).await;
    assert_eq!(alone, refused);
    let twice = [(&one, false), (&one, false)];
    assert_eq!(world.setting((name, 1, &["3"]), &twice).await, refused);
    assert_eq!(world.setting((name, 1, &["6"]), &both).await, refused);
    assert_eq!(world.setting((name, 2, &["3"]), &both).await, Ok(1));
    assert_eq!(world.setting((name, 1, &["5"]), &both).await, refused);

    for left in [2, 1, 0] {
        let answer = world.guess(&person, &phone, WRONG).await;
        assert_eq!(
            answer,
            Err(PinError::Wrong {
                attempts_left: left
            })
        );
        world.clock.pass(60_000);
    }
    assert_eq!(
        world.guess(&person, &phone, PIN).await,
        Err(PinError::Locked)
    );
    world.assert_no_pin();
}

// Verifies: IDN-016.
#[tokio::test(flavor = "multi_thread")]
async fn an_ended_key_signs_nothing_and_never_returns() {
    let world = World::new().await;
    let admins = world.ceremony().await;
    let added = world.staff(11, &[SETTINGS], &admins).await;
    let text = proofs::Value::Text(added.credential.as_str().into());
    let end = world.entry_of(
        (List::StaffKey, ListChange::End),
        added.credential.as_str(),
        &[("kid", text)],
        &[(&admins[0], false)],
    );
    assert_eq!(apply(&world, end).await, Ok(1));
    world.clock.pass(1000);
    let pair = [(&admins[0], false), (&admins[1], true)];
    let again = world.key_entry(&added, &[SETTINGS], &pair);
    assert_eq!(apply(&world, again).await, Err(PinError::ProofInvalid));
    let other = world.staff(12, &[SETTINGS], &admins).await;
    let signers = [(&added, false), (&other, false)];
    let answer = world
        .setting(("identity.pinHistory", 1, &["6"]), &signers)
        .await;
    assert_eq!(answer, Err(PinError::ProofInvalid));
}

fn order(world: &World, number: u64, action: StopAction) -> ListEntry {
    let body = Stop {
        n: number,
        action,
        reason: w("drill"),
        until: None,
    };
    let jti = format!("stp_01jv{number:022}");
    let statement = world.watch.statement(&world.clock, &jti, 60_000, &body);
    ListEntry {
        list: List::Stop,
        change: ListChange::Add,
        content: statement.as_str().as_bytes().to_vec(),
        signatures: Vec::new(),
        co_signed: Vec::new(),
    }
}

fn stop(scope: Scope, level: Option<ServiceLevel>) -> StopAction {
    StopAction::Restrict(Restrict {
        restriction: Restriction::Stop,
        scope,
        level,
    })
}

/// A lift with the signatures of two staff persons over the order.
fn lifted(world: &World, mut entry: ListEntry, number: u64, signers: &[&Staff]) -> ListEntry {
    let jti = format!("stp_01jv{number:022}");
    let content = world.order(StaffKind::StopLift, "watch.Lift", &jti, &entry.content);
    entry.signatures = signers
        .iter()
        .enumerate()
        .map(|(place, staff)| staff.sign(&content, place > 0))
        .collect();
    entry
}

fn lift(scope: Scope, level: Option<ServiceLevel>) -> StopAction {
    StopAction::Lift(UnprovenLift {
        scope,
        level,
        needs: LiftProof::TwoStaff,
    })
}

// Verifies: IDN-012, IDN-016.
// Verifies: RCV-010.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_holds_until_two_staff_persons_lift_it() {
    let world = World::new().await;
    let (person, phone) = (party(1), Phone::new(1));
    world.register(&person, &phone, PIN).await;
    let admins = world.ceremony().await;
    let one = world.staff(11, &[LIFT], &admins).await;
    let two = world.staff(12, &[LIFT], &admins).await;
    let scope = Scope::Party(person.clone());

    let entry = order(&world, 1, stop(scope.clone(), None));
    assert_eq!(apply(&world, entry).await, Ok(1));
    let answer = world.guess(&person, &phone, PIN).await;
    assert_eq!(answer, Err(PinError::Stopped));
    let entry = order(&world, 2, lift(scope.clone(), None));
    assert_eq!(apply(&world, entry).await, Err(PinError::ProofInvalid));
    let entry = order(&world, 2, lift(scope.clone(), None));
    let entry = lifted(&world, entry, 2, &[&one]);
    assert_eq!(apply(&world, entry).await, Err(PinError::ProofInvalid));
    let entry = order(&world, 2, lift(scope, None));
    let entry = lifted(&world, entry, 2, &[&one, &two]);
    assert_eq!(apply(&world, entry).await, Ok(1));
    world.guess(&person, &phone, PIN).await.unwrap();

    // The whole cell: a lift leaves the level that it names.
    let closed = stop(Scope::Cell, Some(ServiceLevel::Closed));
    assert_eq!(apply(&world, order(&world, 3, closed)).await, Ok(1));
    let call = wallet_pin::GetNumber {
        party: None,
        purpose: PinPurpose::SignIn,
        signed_hash: Hash::of(b"bytes"),
    };
    let number = world.service.get_number(&call).await.map(|_| ());
    assert_eq!(number, Err(PinError::ReducedService));
    let entry = order(&world, 4, lift(Scope::Cell, Some(ServiceLevel::Safe)));
    let entry = lifted(&world, entry, 4, &[&one, &two]);
    assert_eq!(apply(&world, entry).await, Ok(1));
    world.guess(&person, &phone, PIN).await.unwrap();
    let new = Phone::new(2);
    let reference = world.registration();
    let call = world
        .new_pin(&party(2), &new, (PIN, PIN), (None, true), &reference)
        .await;
    let answer = world.service.set_pin(&world.call_key(), &call).await;
    assert_eq!(
        answer.map(|set| set.way).err(),
        Some(PinError::ReducedService)
    );
    world.assert_no_pin();
}

async fn enrolment(world: &World, phone: &Phone) -> CheckPin {
    let facts = proofs::PhoneAdd {
        model: w("Model 2"),
        phone_key: phone.thumbprint(),
        approval_key: None,
        first_envelope: None,
    };
    let binding = proofs::Binding {
        reference: world.session(),
        until: world.clock.at(60_000),
    };
    let content = proofs::content(&facts, &binding, proofs::Channel::App).unwrap();
    let typed = world
        .typed(&party(1), content, PIN, &phone.thumbprint().write())
        .await;
    CheckPin {
        party: party(1),
        purpose: typed.content.act().purpose(),
        entry: world.entry(&typed, phone.maker()),
        approval: None,
        proofs: Vec::new(),
    }
}

// Verifies: IDN-029.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_phone_needs_more_than_the_pin() {
    let world = World::new().await;
    world.register(&party(1), &Phone::new(1), PIN).await;
    let admins = world.ceremony().await;
    let one = world.staff(11, &[CONFIRM], &admins).await;
    let two = world.staff(12, &[CONFIRM], &admins).await;
    let new = Phone::new(2);

    let alone = enrolment(&world, &new).await;
    let answer = world.service.check_pin(&world.call_key(), &alone).await;
    assert_eq!(answer, Err(PinError::ProofInvalid));
    assert_eq!(world.tries(&party(1)).await, 0);

    let mut call = enrolment(&world, &new).await;
    let person = party(1).write();
    let content = &call.entry.content;
    let content = world.order(
        StaffKind::Access,
        "identity.ConfirmPerson",
        &person,
        content,
    );
    call.proofs = vec![GivenProof::Branch(vec![one.sign(&content, false)])];
    let answer = world.service.check_pin(&world.call_key(), &call).await;
    assert_eq!(
        answer,
        Err(PinError::ProofInvalid),
        "one person is not enough"
    );

    let signed = vec![one.sign(&content, false), two.sign(&content, false)];
    call.proofs = vec![GivenProof::Branch(signed)];
    world
        .service
        .check_pin(&world.call_key(), &call)
        .await
        .unwrap();
    let phones = "SELECT count(*) FROM pin.known_phone WHERE ended_at IS NULL";
    assert_eq!(world.db.count(phones).await, 2);
    world.assert_no_pin();
}

// Verifies: IDN-016.
#[tokio::test(flavor = "multi_thread")]
async fn a_confirmer_and_a_connector_key_need_their_signatures_and_end_for_good() {
    let world = World::new().await;
    let admins = world.ceremony().await;
    let right = crate::staff::CONFIRMERS;
    let one = world.staff(11, &[right], &admins).await;
    let two = world.staff(12, &[right], &admins).await;
    let key = Hash::of(b"approval key of an agent").write();
    let members = [
        ("key", proofs::Value::Text(key.clone())),
        ("party", proofs::Value::Text(party(3).write())),
    ];
    let added = (List::Confirmer, ListChange::Add);
    let alone = world.entry_of(added, &key, &members, &[(&one, false)]);
    assert_eq!(apply(&world, alone).await, Err(PinError::ProofInvalid));
    let others = [(&admins[0], false), (&admins[1], true)];
    let others = world.entry_of(added, &key, &members, &others);
    assert_eq!(apply(&world, others).await, Err(PinError::ProofInvalid));
    let both = world.entry_of(added, &key, &members, &[(&one, false), (&two, false)]);
    assert_eq!(apply(&world, both.clone_entry()).await, Ok(1));
    // Sent again it counts and changes nothing.
    assert_eq!(apply(&world, both).await, Ok(1));
    let ended = (List::Confirmer, ListChange::End);
    let signers = [(&one, false), (&two, false)];
    let end = world.entry_of(ended, &key, &members[..1], &signers);
    assert_eq!(apply(&world, end).await, Ok(1));
    let open = "SELECT count(*) FROM pin.confirmer WHERE ended_at IS NULL";
    assert_eq!(world.db.count(open).await, 0);
    let unsigned = world.entry_of(
        (List::ConnectorKey, ListChange::End),
        "face-1",
        &[("kid", proofs::Value::Text("face-1".into()))],
        &[],
    );
    assert_eq!(apply(&world, unsigned).await, Err(PinError::ProofInvalid));
}

trait CloneEntry {
    fn clone_entry(&self) -> Self;
}

impl CloneEntry for ListEntry {
    fn clone_entry(&self) -> Self {
        Self {
            list: self.list,
            change: self.change,
            content: self.content.clone(),
            signatures: self
                .signatures
                .iter()
                .map(|signature| wallet_pin::StaffEvidence {
                    content: signature.content.clone(),
                    nonce: signature.nonce,
                    credential: signature.credential.clone(),
                    authenticator_data: signature.authenticator_data.clone(),
                    client_data_json: signature.client_data_json.clone(),
                    signature: signature.signature.clone(),
                })
                .collect(),
            co_signed: self.co_signed.clone(),
        }
    }
}
