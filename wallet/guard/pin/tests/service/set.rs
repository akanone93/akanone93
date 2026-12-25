// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `SetPin`, the recoveries and the reports to the guard.

use std::sync::atomic::Ordering;
use std::time::Duration;

use proofs::{ApprovalId, Hash, PartyId, PinWay, Reference, Seen, SignedBytes, Word as _};
use proofs::{Connector, PersonSeen, PersonWay};
use wallet_pin::{GivenProof, List, ListChange, PhoneEvidence, PinError, PinState, SetPin};

use crate::keys::sign;
use crate::world::{CELL, PINS, Phone, Signer, World, party, w};

const PIN: &str = PINS[0];
const WRONG: &str = PINS[1];
const NEW: &str = PINS[2];
const OTHER: &str = PINS[3];
const DAY: u64 = 24 * 3_600_000;

async fn one_person() -> (World, PartyId, Phone) {
    let world = World::new().await;
    let (person, phone) = (party(1), Phone::new(1));
    world.register(&person, &phone, PIN).await;
    (world, person, phone)
}

async fn change(world: &World, phone: &Phone, new: &str, present: &str) -> SetPin {
    let reference = world.session();
    world
        .new_pin(
            &party(1),
            phone,
            (new, new),
            (Some(present), false),
            &reference,
        )
        .await
}

async fn set(world: &World, call: &SetPin) -> Result<PinWay, PinError> {
    let answer = world.service.set_pin(&world.call_key(), call).await;
    answer.map(|set| set.way)
}

// Verifies: IDN-014, IDN-115, IDN-015, IDN-005.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_replaces_the_pin_once_and_reports_it_until_the_guard_confirms() {
    let (world, person, phone) = one_person().await;
    assert_eq!(world.guard.reports.lock().unwrap().len(), 1);
    world.guard.silent.store(true, Ordering::SeqCst);
    world.clock.pass(1000);
    let call = change(&world, &phone, NEW, PIN).await;
    let key = world.call_key();
    let done = world.service.set_pin(&key, &call).await.unwrap();
    assert!(done.way == PinWay::Changed && done.proof.is_none());
    let again = world.service.set_pin(&key, &call).await.unwrap();
    assert_eq!(again.set_at, done.set_at);
    let open = "SELECT count(*) FROM pin.report WHERE confirmed_at IS NULL";
    assert_eq!(world.db.count(open).await, 1);
    assert_eq!(world.service.send_reports().await.unwrap(), 0);
    // The proof says when the PIN was set, also while the guard has not heard of it.
    let proof = world.guess(&person, &phone, NEW).await.unwrap();
    assert!(world.proof(&proof) == (person.clone(), done.set_at, PinWay::Changed));
    world.guard.silent.store(false, Ordering::SeqCst);
    world.clock.pass(120_000);
    assert_eq!(world.service.send_reports().await.unwrap(), 1);
    assert_eq!(world.db.count(open).await, 0);
    assert_eq!(world.guard.reports.lock().unwrap().len(), 2);
    let old = world.guess(&person, &phone, PIN).await;
    assert_eq!(old, Err(PinError::Wrong { attempts_left: 4 }));
    let back = change(&world, &phone, PIN, NEW).await;
    assert_eq!(set(&world, &back).await, Err(PinError::UsedBefore));
    assert_eq!(world.tries(&person).await, 0, "the present PIN was right");
    world.guess(&person, &phone, NEW).await.unwrap();
    world.assert_no_pin();
}

// Verifies: IDN-115, IDN-006, IDN-005.
// Example: IDN-115/a.
// Example: IDN-115/b.
#[tokio::test(flavor = "multi_thread")]
async fn entries_that_differ_are_weak_or_are_not_together_change_nothing() {
    let (world, person, phone) = one_person().await;
    let reference = world.session();
    let differ = world
        .new_pin(
            &person,
            &phone,
            (NEW, OTHER),
            (Some(PIN), false),
            &reference,
        )
        .await;
    assert_eq!(set(&world, &differ).await, Err(PinError::EntriesDiffer));
    let weak = change(&world, &phone, "111111", PIN).await;
    assert_eq!(set(&world, &weak).await, Err(PinError::TooWeak));
    let mut taken = change(&world, &phone, NEW, PIN).await;
    let own = change(&world, &phone, OTHER, PIN).await;
    taken.first = own.first;
    taken.second = own.second;
    assert_eq!(set(&world, &taken).await, Err(PinError::EnvelopeInvalid));
    assert_eq!(world.tries(&person).await, 0, "none of them is an attempt");
    let wrong = change(&world, &phone, NEW, WRONG).await;
    let answer = set(&world, &wrong).await;
    assert_eq!(answer, Err(PinError::Wrong { attempts_left: 4 }));
    assert_eq!(world.tries(&person).await, 1);
    world.guess(&person, &phone, PIN).await.unwrap();
    let state = world.service.get_state(&person).await.unwrap();
    assert!(matches!(state.set, Some((_, PinWay::First))));
    world.assert_no_pin();
}

// Verifies: IDN-014.
#[tokio::test(flavor = "multi_thread")]
async fn an_expected_person_and_one_with_a_pin_get_none_without_proofs() {
    let world = World::new().await;
    let (person, guardian, phone) = (party(5), party(6), Phone::new(5));
    world.service.expect_person(&person, None).await.unwrap();
    world.service.expect_person(&person, None).await.unwrap();
    let other = world.service.expect_person(&person, Some(&guardian)).await;
    assert_eq!(other, Err(PinError::KeyReused));
    let reference = world.registration();
    let call = world
        .new_pin(&person, &phone, (PIN, PIN), (None, true), &reference)
        .await;
    assert_eq!(set(&world, &call).await, Err(PinError::ProofInvalid));
    let state = world.service.get_state(&person).await.unwrap();
    assert!(matches!(state.state, PinState::NotSet));
    let refused = "SELECT count(*) FROM pin.signal WHERE kind = 'recovery_proof_refused'";
    assert_eq!(world.db.count(refused).await, 1);
    world.register(&party(7), &Phone::new(7), PIN).await;
    let reference = world.registration();
    let again = world
        .new_pin(
            &party(7),
            &Phone::new(8),
            (NEW, NEW),
            (None, true),
            &reference,
        )
        .await;
    assert_eq!(set(&world, &again).await, Err(PinError::ProofInvalid));
    world.assert_no_pin();
}

fn approval(number: u64) -> ApprovalId {
    w(&format!("apr_01jv{number:022}"))
}

/// The entries of a forgotten PIN on the registered phone.
async fn forgotten(world: &World, phone: &Phone, id: &ApprovalId, new: &str) -> SetPin {
    let reference = Reference::Approval(id.clone());
    let mut call = world
        .new_pin(&party(1), phone, (new, new), (None, false), &reference)
        .await;
    call.approval = Some(id.clone());
    call
}

fn own_phone(world: &World, phone: &Phone, content: &[u8]) -> GivenProof {
    let shown = world.shown();
    let signed = SignedBytes::new(&w(CELL), content, &shown);
    GivenProof::OwnPhone(PhoneEvidence {
        public: phone.public,
        signature: sign(&phone.key, signed.as_bytes()),
        shown,
    })
}

/// A connector whose key two administrators have entered.
async fn connector(world: &World) -> Signer {
    let staff = world.ceremony().await;
    let signer = Signer::new("face-1", "connector-face");
    let public = signer.part_key().public;
    let coordinate = |from: usize| {
        let part: [u8; 32] = public[from..from + 32].try_into().unwrap();
        proofs::Value::Text(Hash::from(part).write())
    };
    let text = |text: &str| proofs::Value::Text(text.into());
    let members = [
        ("kid", text("face-1")),
        ("alg", text("ES256")),
        ("iss", text("connector-face")),
        ("x", coordinate(1)),
        ("y", coordinate(33)),
    ];
    let entry = world.entry_of(
        (List::ConnectorKey, ListChange::Add),
        "face-1",
        &members,
        &[(&staff[0], false), (&staff[1], true)],
    );
    world.service.apply_entries(&[entry]).await.unwrap();
    signer
}

fn face(world: &World, signer: &Signer, person: &PartyId, content: &[u8]) -> GivenProof {
    let body = Connector {
        connector: w("face"),
        external_ref: w("check-1"),
        raw_hash: Hash::of(b"answer"),
        seen: Seen::Person(PersonSeen {
            subject: person.clone(),
            content: Some(Hash::of(content)),
            way: PersonWay::Face,
            network_time: world.clock.now(),
        }),
    };
    let jti = format!("seen-{}", world.clock.draw());
    let statement = signer.statement(&world.clock, &jti, 60_000, &body);
    GivenProof::Face(statement.as_str().to_owned())
}

// Verifies: IDN-014, IDN-008.
// Example: IDN-014/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_approved_recovery_without_good_proofs_changes_no_pin() {
    let (world, person, phone) = one_person().await;
    let id = approval(1);
    world.service.open_recovery(&id, &person).await.unwrap();
    let mut call = forgotten(&world, &phone, &id, NEW).await;
    let old = world.content(&proofs::Entry::SignIn, &world.session());
    let old = old.write().unwrap().into_bytes();
    let invented = GivenProof::Face("eyJh.eyJi.c2ln".into());
    call.proofs = vec![own_phone(&world, &phone, &old), invented];
    let before = world.service.get_state(&person).await.unwrap().set;
    assert_eq!(set(&world, &call).await, Err(PinError::ProofInvalid));
    let after = world.service.get_state(&person).await.unwrap().set;
    assert!(before == after);
    let refused = "SELECT count(*) FROM pin.signal WHERE kind = 'recovery_proof_refused'";
    assert_eq!(world.db.count(refused).await, 1);
    world.guess(&person, &phone, PIN).await.unwrap();
    world.assert_no_pin();
}

// Verifies: IDN-014, IDN-008.
#[tokio::test(flavor = "multi_thread")]
async fn a_full_set_recovers_a_locked_pin_and_each_proof_counts_once() {
    let (world, person, phone) = one_person().await;
    let signer = connector(&world).await;
    for pause in [0, 0, 0, 60_000, 900_000] {
        world.clock.pass(pause);
        world.guess(&person, &phone, WRONG).await.unwrap_err();
    }
    assert_eq!(
        world.guess(&person, &phone, PIN).await,
        Err(PinError::Locked)
    );
    let id = approval(2);
    world.service.open_recovery(&id, &person).await.unwrap();
    let mut call = forgotten(&world, &phone, &id, NEW).await;
    let content = call.first.content.clone();
    call.proofs = vec![own_phone(&world, &phone, &content), GivenProof::Wait];
    let early = set(&world, &call).await;
    let after = Duration::from_millis(DAY);
    assert_eq!(early, Err(PinError::RecoveryWaiting { after }));
    let mut call = forgotten(&world, &phone, &id, NEW).await;
    let content = call.first.content.clone();
    call.proofs = vec![
        own_phone(&world, &phone, &content),
        face(&world, &signer, &person, &content),
    ];
    assert_eq!(set(&world, &call).await, Ok(PinWay::Recovered));
    assert_eq!(world.tries(&person).await, 0);
    world.guess(&person, &phone, NEW).await.unwrap();

    // The same proofs open nothing again, and a stopped recovery opens nothing.
    let id = approval(3);
    world.service.open_recovery(&id, &person).await.unwrap();
    let mut replay = forgotten(&world, &phone, &id, OTHER).await;
    replay.proofs = call.proofs;
    assert_eq!(set(&world, &replay).await, Err(PinError::ProofInvalid));
    world.service.stop_recovery(&id).await.unwrap();
    world.service.stop_recovery(&id).await.unwrap();
    let again = world.service.open_recovery(&id, &person).await;
    assert_eq!(again, Err(PinError::ProofInvalid));
    let mut stopped = forgotten(&world, &phone, &id, OTHER).await;
    let content = stopped.first.content.clone();
    stopped.proofs = vec![
        own_phone(&world, &phone, &content),
        face(&world, &signer, &person, &content),
    ];
    assert_eq!(set(&world, &stopped).await, Err(PinError::ProofInvalid));
    world.assert_no_pin();
}

// Verifies: IDN-008, IDN-012.
#[tokio::test(flavor = "multi_thread")]
async fn an_ended_pin_and_an_ended_phone_stay_ended() {
    let (world, person, phone) = one_person().await;
    let ended = world.service.end_phone(&person, phone.thumbprint()).await;
    assert!(ended.unwrap() == phone.thumbprint());
    let ended = "SELECT count(*) FROM pin.known_phone WHERE ended_at IS NOT NULL";
    assert_eq!(world.db.count(ended).await, 1);
    let state = world.service.end_pin(&person).await.unwrap();
    assert!(matches!(state, PinState::Ended));
    assert_eq!(
        world.guess(&person, &phone, PIN).await,
        Err(PinError::NotSet)
    );
    let change = change(&world, &phone, NEW, PIN).await;
    assert_eq!(set(&world, &change).await, Err(PinError::NotSet));
    let nobody = world.service.end_pin(&party(9)).await.unwrap();
    assert!(matches!(nobody, PinState::NotSet));
    world.assert_no_pin();
}

// Verifies: IDN-014.
#[tokio::test(flavor = "multi_thread")]
async fn a_child_with_a_guardian_needs_the_guardian_for_the_first_pin() {
    let world = World::new().await;
    let admins = world.ceremony().await;
    let right = crate::staff::CONFIRM;
    let one = world.staff(11, &[right], &admins).await;
    let two = world.staff(12, &[right], &admins).await;
    let (person, phone) = (party(5), Phone::new(5));
    let guardian = party(6);
    world
        .service
        .expect_person(&person, Some(&guardian))
        .await
        .unwrap();
    let reference = world.registration();
    let mut call = world
        .new_pin(&person, &phone, (PIN, PIN), (None, true), &reference)
        .await;
    let object = person.write();
    let content = world.order(
        proofs::StaffKind::Access,
        "identity.ConfirmPerson",
        &object,
        &call.first.content,
    );
    let signed = vec![one.sign(&content, false), two.sign(&content, false)];
    call.proofs = vec![GivenProof::Branch(signed)];
    assert_eq!(set(&world, &call).await, Err(PinError::GuardianNeeded));
    world.assert_no_pin();
}
