// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Keys of persons on a real database: enrolment, end, reports and the quiet period.

use std::sync::atomic::Ordering;

use proofs::{
    Binding, Channel, PhoneAdd, PinWay, Reference, SessionId, SignedBytes, Word as _, content,
};

use super::bench::{Pair, id, noon, party, shown, text};
use super::stored::World;
use crate::refusal::GuardError::{CapReached, EnrolmentInvalid, EvidenceInvalid, GuardUnavailable};
use crate::request::{Confirmation, ConfirmationMethod};
use crate::service::Enrolment;
use crate::time::{HOUR, after};

impl World {
    pub(super) fn identity(&self) -> String {
        self.cell.home.identity_part.clone()
    }

    fn pin_part(&self) -> String {
        self.cell.home.pin.identity.clone()
    }

    /// A phone of person 1 with keys of its own, as `identity` hands it over.
    fn enrolment(&self, n: u8, change: impl FnOnce(&mut proofs::PinProof)) -> Enrolment {
        let (phone, approval) = (Pair::new(120 + n), Pair::new(180 + n));
        let facts = PhoneAdd {
            model: proofs::Line::read("Model 7").unwrap(),
            phone_key: phone.thumbprint(),
            approval_key: Some(approval.thumbprint()),
            first_envelope: None,
        };
        let binding = Binding {
            reference: Reference::Session(id::<SessionId>("ses", u64::from(n))),
            until: after(noon(), HOUR),
        };
        let content = content(&facts, &binding, Channel::App).unwrap();
        let (content, shown) = (content.write().unwrap(), shown());
        let bytes = SignedBytes::new(&id("cel", 0), content.as_bytes(), shown.as_bytes());
        let proof = self.cell.pin(u64::from(n), &party(1), bytes.hash(), change);
        Enrolment {
            party: party(1),
            phone_key: phone.public.clone(),
            approval_key: Some(approval.public.clone()),
            confirmation: Confirmation {
                method: ConfirmationMethod::Pin,
                challenge: bytes.challenge(),
                signature: Some(phone.sign(bytes.as_bytes())),
                key: Some(phone.thumbprint()),
                device: text("device-1"),
                pin_proof: Some(proof),
                to_name: None,
                content,
                shown,
            },
        }
    }

    async fn keys(&self) -> i64 {
        self.db
            .count("SELECT count(*) FROM guard.approval_key")
            .await
    }
}

/// A request of a high amount, above the cap of a quiet person.
async fn large(world: &World) -> Result<String, crate::refusal::GuardError> {
    let confirmed = world
        .phone
        .confirm(&super::decision::payment(), &super::decision::quote(1));
    let mut request = world.request(1, 1);
    request.evidence = vec![crate::request::Evidence::Person(vec![confirmed])];
    world.ask(&request).await
}

// Verifies: GRD-010, GRD-011.
#[tokio::test]
async fn a_new_key_enters_once_and_its_person_is_quiet() {
    let world = World::new(50_000_000).await;
    let guard = world.guard();
    let enrolment = world.enrolment(1, |_| ());
    guard
        .register_key(&world.identity(), &enrolment)
        .await
        .unwrap();
    guard
        .register_key(&world.identity(), &enrolment)
        .await
        .unwrap();
    assert_eq!(world.keys().await, 4);
    let ended = "SELECT count(*) FROM guard.approval_key WHERE ended";
    assert_eq!(world.db.count(ended).await, 0);
    let answer = large(&world).await;
    assert!(answer.is_ok(), "500.00 is within the quiet cap: {answer:?}");
}

// Verifies: GRD-010.
#[tokio::test]
async fn an_enrolment_with_one_part_wrong_is_refused() {
    let world = World::new(1_000_000).await;
    let guard = world.guard();
    let identity = world.identity();
    let good = world.enrolment(1, |_| ());
    let engine = world.engine();
    let wrong = guard.register_key(&engine, &good).await;
    assert_eq!(wrong, Err(EvidenceInvalid));
    let mut all = vec![
        world.enrolment(2, |proof| proof.subject = party(2)),
        world.enrolment(3, |proof| proof.signed_hash = proofs::Hash::of(b"other")),
        world.enrolment(4, |proof| proof.purpose = proofs::PinPurpose::View),
    ];
    let mut substituted = world.enrolment(5, |_| ());
    substituted.approval_key = Some(Pair::new(99).public);
    let mut other_person = world.enrolment(6, |_| ());
    other_person.party = party(2);
    let mut no_proof = world.enrolment(7, |_| ());
    no_proof.confirmation.pin_proof = None;
    all.extend([substituted, other_person, no_proof]);
    for enrolment in &all {
        let answer = guard.register_key(&identity, enrolment).await;
        assert_eq!(answer, Err(EnrolmentInvalid));
    }
    assert_eq!(world.keys().await, 2);
}

// Verifies: GRD-010.
#[tokio::test]
async fn a_key_of_one_person_never_comes_to_another_and_an_ended_one_never_back() {
    let world = World::new(1_000_000).await;
    let guard = world.guard();
    let identity = world.identity();
    let good = world.enrolment(1, |_| ());
    guard.register_key(&identity, &good).await.unwrap();
    let mut theirs = world.enrolment(1, |_| ());
    theirs.party = party(2);
    assert_eq!(
        guard.register_key(&identity, &theirs).await,
        Err(EnrolmentInvalid)
    );
    let thumbprint = good.confirmation.key.unwrap();
    guard.end_key(&identity, thumbprint).await.unwrap();
    assert_eq!(
        guard.register_key(&identity, &good).await,
        Err(EnrolmentInvalid)
    );
    // An end that arrives before the key.
    let late = world.enrolment(2, |_| ());
    let thumbprint = late.confirmation.key.unwrap();
    guard.end_key(&identity, thumbprint).await.unwrap();
    assert_eq!(
        guard.register_key(&identity, &late).await,
        Err(EnrolmentInvalid)
    );
}

// Verifies: GRD-014.
#[tokio::test]
async fn an_ended_key_pays_nothing_also_in_a_request_that_runs_at_that_moment() {
    let world = World::new(1_000_000).await;
    let request = world.request(1, 1);
    let thumbprint = world.phone.approval.thumbprint();
    let owner = world.db.as_owner_again().await;
    owner
        .batch_execute("BEGIN; SELECT * FROM guard.head FOR UPDATE")
        .await
        .unwrap();
    let guard = world.guard();
    let identity = world.identity();
    let end = tokio::spawn(async move { guard.end_key(&identity, thumbprint).await });
    world.db.waiting(1).await;
    let (guard, engine) = (world.guard(), world.engine());
    let ask = tokio::spawn(async move { guard.request_permit(&engine, &request).await });
    world.db.waiting(2).await;
    owner.batch_execute("COMMIT").await.unwrap();
    end.await.unwrap().unwrap();
    assert_eq!(ask.await.unwrap().unwrap_err(), EvidenceInvalid);
    assert_eq!(world.granted().await, 0);
}

// Verifies: GRD-011.
#[tokio::test]
async fn a_recovered_pin_and_a_changed_number_start_the_quiet_period() {
    let cases = [
        (Some(PinWay::Recovered), true),
        (Some(PinWay::Changed), false),
        (None, true),
    ];
    for (way, quiet) in cases {
        let world = World::new(50_000_000).await;
        let guard = world.guard();
        match way {
            Some(way) => guard
                .report_pin_set(&world.pin_part(), &party(1), noon(), way)
                .await
                .unwrap(),
            None => guard
                .report_phone_change(&world.identity(), &party(1), noon())
                .await
                .unwrap(),
        }
        let count = world.db.count("SELECT count(*) FROM guard.quiet").await;
        assert_eq!(count, i64::from(quiet));
    }
    let world = World::new(50_000_000).await;
    let guard = world.guard();
    let wrong = guard
        .report_pin_set(&world.identity(), &party(1), noon(), PinWay::Recovered)
        .await;
    assert_eq!(wrong, Err(EvidenceInvalid));
    let wrong = guard
        .report_phone_change(&world.engine(), &party(1), noon())
        .await;
    assert_eq!(wrong, Err(EvidenceInvalid));
    // Above the quiet cap of 10,000.00: refused while quiet.
    guard
        .report_phone_change(&world.identity(), &party(1), noon())
        .await
        .unwrap();
    let mut request = world.request(1, 1);
    let mut facts = super::decision::payment();
    facts.amount = super::bench::money(1_500_000);
    let confirmed = world.phone.confirm(&facts, &super::decision::quote(1));
    request.evidence = vec![crate::request::Evidence::Person(vec![confirmed])];
    request.instruction = world.cell.instruction(|body| {
        body.amount = proofs::Amount::new(1_500_000).unwrap();
    });
    let answer = world.ask(&request).await;
    assert!(matches!(answer, Err(CapReached { .. })), "{answer:?}");
}

// Verifies: GRD-017.
#[tokio::test]
async fn more_new_phones_in_an_hour_than_the_cap_all_wait() {
    let world = World::new(1_000_000).await;
    let guard = world.guard();
    let waiting = "SELECT count(*) FROM guard.approval_key WHERE waiting";
    for n in 1..=5 {
        let enrolment = world.enrolment(n, |_| ());
        guard
            .register_key(&world.identity(), &enrolment)
            .await
            .unwrap();
    }
    assert_eq!(world.db.count(waiting).await, 0);
    let sixth = world.enrolment(6, |_| ());
    guard.register_key(&world.identity(), &sixth).await.unwrap();
    assert_eq!(world.db.count(waiting).await, 12);
}

// Verifies: GRD-011, GRD-014.
#[tokio::test]
async fn a_clock_set_back_adds_no_key_and_still_ends_one() {
    let world = World::new(1_000_000).await;
    world.ask(&world.request(1, 1)).await.unwrap();
    let enrolment = world.enrolment(1, |_| ());
    world.at.0.fetch_sub(500, Ordering::SeqCst);
    let guard = world.guard();
    let answer = guard.register_key(&world.identity(), &enrolment).await;
    assert_eq!(answer, Err(GuardUnavailable));
    let thumbprint = world.phone.approval.thumbprint();
    guard.end_key(&world.identity(), thumbprint).await.unwrap();
    let ended = "SELECT count(*) FROM guard.approval_key WHERE ended";
    assert_eq!(world.db.count(ended).await, 1);
}

// Verifies: GRD-014.
#[tokio::test]
async fn the_role_of_the_program_cannot_bring_a_key_back_or_date_it_back() {
    let world = World::new(1_000_000).await;
    world.ask(&world.request(1, 1)).await.unwrap();
    let thumbprint = world.phone.approval.thumbprint();
    world
        .guard()
        .end_key(&world.identity(), thumbprint)
        .await
        .unwrap();
    let module = world.db.as_module().await;
    let added = format!(
        "INSERT INTO guard.approval_key (thumbprint, party_id, kind, public_key, added_at) \
         VALUES ('x', '{}', 'approval', decode(repeat('04', 65), 'hex'), 0)",
        party(1).write()
    );
    for sql in [
        added.as_str(),
        "UPDATE guard.approval_key SET ended = false WHERE ended",
        "UPDATE guard.approval_key SET party_id = 'x'",
        "DELETE FROM guard.ended_key",
        "DELETE FROM guard.quiet",
    ] {
        assert!(module.batch_execute(sql).await.is_err(), "{sql}");
    }
}
