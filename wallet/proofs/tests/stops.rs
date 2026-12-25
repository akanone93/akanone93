// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Stop orders, lifts that are not proven yet, and lists of staff keys.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use proofs::{
    Checked, Draft, Hash, Kind, LiftProof, Refusal, SentEvidence, ServiceLevel, StaffKey,
    StaffKeys, Statement, Stop, StopAction,
};
use support::staff_keys::{LIST_ID, next_keys, staff_keys};
use support::stops::{PERSON_SCOPE, STOP_ID, lift, own_lift, stop, two_proofs};
use support::{
    CELL, ED25519, ISSUER, Judged, OTHER_P256, P256, Register, TestKey, common, common_of,
    expected, unhex, w,
};

fn checked<T: Judged>(jti: &str, body: &T) -> Statement<Checked<T>> {
    let cell = w(CELL);
    let keys = [&P256, &ED25519].map(|key| key.entry::<T>(ISSUER, CELL));
    let keys = proofs::Keys::new(keys.into()).unwrap();
    let common = common_of(jti, body);
    let second = support::needs_two::<T>().then(|| P256.make(&common, body));
    let made = ED25519.make(&common, body);
    T::judge(
        made,
        second.as_ref(),
        &expected(&cell),
        &keys,
        Register::First,
    )
    .unwrap()
}

fn draft<T: Kind>(jti: &str, body: &T) -> Option<Refusal> {
    Draft::new(P256.alg, &w(P256.kid), &common(jti), body).err()
}

// Verifies: PRF-001. The signature of the watch is right in both cases, and still the type says
// whose word is missing.
#[test]
fn a_checked_lift_names_the_proof_that_is_still_needed() {
    let of_the_cell = Stop {
        action: lift("cell", Some(ServiceLevel::Normal), LiftProof::TwoStaff),
        ..stop()
    };
    let checked_lift = checked(STOP_ID, &of_the_cell);
    let StopAction::Lift(order) = &checked_lift.body().action else {
        panic!("a lift")
    };
    assert!(order.needs == LiftProof::TwoStaff);
    let own = checked(STOP_ID, &own_lift(two_proofs()));
    let StopAction::Lift(order) = &own.body().action else {
        panic!("a lift")
    };
    let LiftProof::Person(proofs) = &order.needs else {
        panic!("the evidence of the person")
    };
    assert!(*proofs == two_proofs());
    let restriction = checked(STOP_ID, &stop());
    assert!(matches!(restriction.body().action, StopAction::Restrict(_)));
}

// Verifies: PRF-001. Only the person who has asked for a stop can prove its end alone, and only
// with two different proofs.
#[test]
fn a_lift_with_evidence_is_for_an_own_stop_only() {
    let refused = |body: Stop| draft(STOP_ID, &body);
    assert_eq!(refused(own_lift(two_proofs())), None);
    let other_reason = Stop {
        reason: w("cover_missing"),
        ..own_lift(two_proofs())
    };
    assert_eq!(refused(other_reason), Some(Refusal::Content));
    let other_scope = Stop {
        action: lift("key:guard-7", None, LiftProof::Person(two_proofs())),
        ..own_lift(two_proofs())
    };
    assert_eq!(refused(other_scope), Some(Refusal::Content));
    let [first, second]: [SentEvidence; 2] = two_proofs().try_into().ok().unwrap();
    for proofs in [
        vec![first.clone()],
        vec![first.clone(), first.clone()],
        vec![first.clone(), second.clone(), first.clone()],
    ] {
        assert_eq!(refused(own_lift(proofs)), Some(Refusal::Content));
    }
    let bare = SentEvidence {
        pin_proof: None,
        ..second
    };
    assert_eq!(refused(own_lift(vec![first, bare])), Some(Refusal::Content));
    let with_level = Stop {
        action: lift(PERSON_SCOPE, Some(ServiceLevel::Safe), LiftProof::TwoStaff),
        ..stop()
    };
    assert_eq!(refused(with_level), Some(Refusal::Content));
}

// Verifies: PRF-001. A step to a wider level is a lift, whatever the order calls itself.
#[test]
fn levels_have_an_order() {
    use ServiceLevel::{Closed, Normal, ReadOnly, Safe, Tightened};
    let levels = [Normal, Tightened, Safe, ReadOnly, Closed];
    for (place, level) in levels.iter().enumerate() {
        for (other_place, other) in levels.iter().enumerate() {
            assert_eq!(level.is_wider_than(*other), place < other_place);
        }
    }
}

// Verifies: PRF-001, PRF-014. The number of a list and the hash of the payload before tie the
// lists of a cell to each other, whoever has signed them.
#[test]
fn a_list_of_staff_keys_follows_the_one_before() {
    let first = checked(LIST_ID, &staff_keys());
    assert_eq!(first.follows(None), Ok(()));
    let taken = Some((1, first.payload_hash()));
    let next = checked(LIST_ID, &next_keys(first.payload_hash()));
    assert_eq!(next.follows(taken), Ok(()));
    assert_eq!(first.follows(taken), Err(Refusal::Differs));
    assert_eq!(next.follows(None), Err(Refusal::Differs));
    let other = Some((1, Hash::of(b"another list")));
    assert_eq!(next.follows(other), Err(Refusal::Differs));
    let later = Some((2, first.payload_hash()));
    assert_eq!(next.follows(later), Err(Refusal::Differs));
    assert_eq!(
        next.follows(Some((u64::MAX, next.payload_hash()))),
        Err(Refusal::Differs)
    );
}

// Verifies: PRF-001, PRF-014. The register knows a list by its payload, so the two signatures may
// come in either order.
#[test]
fn a_list_counts_once_whichever_signature_comes_first() {
    let cell = w(CELL);
    let keys = [&P256, &ED25519].map(|key| key.entry::<StaffKeys>(ISSUER, CELL));
    let keys = proofs::Keys::new(keys.into()).unwrap();
    let common = common_of(LIST_ID, &staff_keys());
    let made = |key: &TestKey| key.make(&common, &staff_keys());
    let entry = |one: &TestKey, other: &TestKey| {
        let unused = made(one).verify_both::<StaffKeys>(&made(other), &expected(&cell), &keys);
        unused.unwrap().entry().hash()
    };
    assert_eq!(entry(&P256, &ED25519), entry(&ED25519, &P256));
}

// Verifies: PRF-001. A key that no security key can have does not come into a list.
#[test]
fn a_staff_key_is_checked_when_it_is_written() {
    let made = |credential: &[u8], public: &[u8], first, last| {
        let staff = w("stf_01jv0000000000000000000000");
        StaffKey::new(staff, credential, public, (w(first), w(last))).err()
    };
    let (public, day) = (unhex(OTHER_P256.public), "2026-12-22");
    assert_eq!(made(b"c", &public, day, day), None);
    assert_eq!(made(&[7; 1023], &public, day, day), None);
    assert_eq!(made(&[7; 1024], &public, day, day), Some(Refusal::Content));
    assert_eq!(made(b"", &public, day, day), Some(Refusal::Content));
    let before = "2026-12-21";
    assert_eq!(made(b"c", &public, day, before), Some(Refusal::Content));
    let (beside, _) = public.split_at(64);
    assert_eq!(made(b"c", beside, day, day), Some(Refusal::Key));
}
