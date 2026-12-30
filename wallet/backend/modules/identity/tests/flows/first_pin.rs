// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The first PIN: what it needs, and who never gets one.

use identity::{CompleteSignInRequest, IdentityConfirmation, IdentityError as E};
use identity::{IdentityPinEntries, IdentityPinState};
use identity::{IdentitySealedPin, SetPinRequest, SetPinResponse};
use identity::{Settings, op};
use kit_contract::Halt;
use kit_ids::{Instant, SessionId};
use proofs::{Binding, Channel, Entry, Reference, SignedBytes, Word};

use crate::guardian::{guarded, yes};
use crate::newphone::{NUMBER, add_proof, code, face, register, start_by_number};
use crate::phone::{Phone, row_id, unbase64};
use crate::pin::text;
use crate::recovery::events;
use crate::recovery_pin::{PinDouble, Recovering, SetAnswer, recovering};
use crate::world::{PARTY, PhoneKey, World, cell, public, shown};

type Doubled = World<PinDouble>;

const FIRST: &[u8] = b"envelope-of-the-first-entry";

/// A world in which the person has no PIN yet.
pub(crate) async fn fresh() -> Recovering {
    let fresh = recovering(Settings::default()).await;
    *fresh.world.answers.pin_says.lock().unwrap() = Some(IdentityPinState::NotSet);
    fresh
}

/// A sign-in by number with its phone.
pub(crate) struct Beginning {
    pub(crate) session: SessionId,
    until: Instant,
    pub(crate) keys: Phone,
    content: Vec<u8>,
}

pub(crate) async fn registered(world: &Doubled) -> Beginning {
    let (session, until) = start_by_number(world, NUMBER).await;
    let keys = Phone {
        phone_key: PhoneKey::new(),
        approval_key: PhoneKey::new(),
    };
    let answer = register(world, session, &keys).await.unwrap();
    Beginning {
        session,
        until,
        keys,
        content: unbase64(answer.content.as_str()),
    }
}

/// Everything before the PIN.
pub(crate) async fn proven(world: &Doubled) -> Beginning {
    let beginning = registered(world).await;
    code(world, beginning.session).await;
    add_proof(world, beginning.session, face()).await.unwrap();
    beginning
}

fn sealed(key: &PhoneKey, envelope: &[u8], content: &[u8]) -> IdentitySealedPin {
    let shown = shown();
    let signed = SignedBytes::new(&cell(), content, shown.as_bytes());
    IdentitySealedPin {
        envelope: text(envelope),
        content: text(content),
        shown: text(shown.as_bytes()),
        signature: Some(text(&key.sign(signed.as_bytes()))),
        ussd_input: None,
        to_name: None,
    }
}

impl Beginning {
    fn content(&self, entry: &Entry) -> Vec<u8> {
        let millis = u64::try_from(self.until.unix_millis()).unwrap();
        let binding = Binding {
            reference: Reference::read(&self.session.to_string()).unwrap(),
            until: proofs::Instant::from_millis(millis).unwrap(),
        };
        let content = proofs::content(entry, &binding, Channel::App);
        content.unwrap().write().unwrap().into_bytes()
    }

    fn again(&self) -> Vec<u8> {
        self.content(&Entry::PinAgain(proofs::Hash::of(FIRST)))
    }

    pub(crate) fn entries(&self) -> IdentityPinEntries {
        let key = &self.keys.phone_key;
        IdentityPinEntries {
            first: sealed(key, FIRST, &self.content(&Entry::PinNew)),
            second: sealed(key, b"envelope-2", &self.again()),
        }
    }
}

pub(crate) async fn set_pin(
    world: &Doubled,
    session: SessionId,
    entries: IdentityPinEntries,
) -> Result<SetPinResponse, Halt<E>> {
    let request = SetPinRequest {
        session_id: session,
        entries,
    };
    let admitted = public::<op::SetPin>();
    let mut context = world.context();
    world
        .sign_in
        .set_pin(&mut context, &admitted, request)
        .await
}

/// The sign-in with the new PIN, which makes the phone trusted.
pub(crate) async fn complete(
    world: &Doubled,
    beginning: &Beginning,
) -> Result<identity::CompleteSignInResponse, Halt<E>> {
    let sent = sealed(&beginning.keys.phone_key, b"envelope-3", &beginning.content);
    let request = CompleteSignInRequest {
        session_id: beginning.session,
        confirmation: Some(IdentityConfirmation::SealedPin(sent)),
        passkey: None,
        replaced_device_id: None,
    };
    let admitted = public::<op::CompleteSignIn>();
    let mut context = world.context();
    world
        .sign_in
        .complete_sign_in(&mut context, &admitted, request)
        .await
}

fn refused(answer: Result<SetPinResponse, Halt<E>>, error: &E) {
    match answer {
        Err(Halt::Module(found)) => assert_eq!(found, *error),
        other => panic!("not {error:?}: {other:?}"),
    }
}

/// Trusted phones, marks and calls to the PIN service.
pub(crate) fn stand(world: &Doubled, told: &crate::recovery_pin::Told) -> [usize; 3] {
    let count = |query: &str| world.db.ask(query).trim().parse().unwrap();
    [
        count("SELECT count(*) FROM identity.device WHERE state = 'trusted'"),
        count("SELECT count(*) FROM identity.first_pin"),
        told.set.lock().unwrap().len(),
    ]
}

// Verifies: IDN-014, IDN-115.
#[tokio::test(flavor = "multi_thread")]
async fn both_entries_set_the_first_pin_once_and_trust_no_phone() {
    let Recovering { world, told } = fresh().await;
    let beginning = proven(&world).await;
    let done = set_pin(&world, beginning.session, beginning.entries())
        .await
        .unwrap();
    assert_eq!(stand(&world, &told), [0, 1, 1]);
    {
        let set = told.set.lock().unwrap();
        // Nobody is expected: no proof is handed over; the number only refuses a weak PIN.
        assert!(set[0].proofs.is_empty() && set[0].approval_id.is_none());
        assert!(set[0].entries.present.is_none() && set[0].phone.is_some());
    }
    assert_eq!(events(&world, "pinChanged"), "1");
    assert_eq!(events(&world, "deviceRegistered"), "0");
    // The same entries get the same answer; other entries get nothing.
    let again = set_pin(&world, beginning.session, beginning.entries()).await;
    assert_eq!(again.unwrap().pin_set_at, done.pin_set_at);
    let mut other = beginning.entries();
    other.second = sealed(&beginning.keys.phone_key, b"envelope-3", &beginning.again());
    refused(
        set_pin(&world, beginning.session, other).await,
        &E::ProofInvalid,
    );
    assert_eq!(stand(&world, &told), [0, 1, 1]);
    // Once the person has a phone, no sign-in sets a first PIN, also while the PIN service
    // would say that there is none. The database says the same to the role of the module.
    let second = proven(&world).await;
    complete(&world, &beginning).await.unwrap();
    refused(
        set_pin(&world, second.session, second.entries()).await,
        &E::ProofInvalid,
    );
    assert_eq!(stand(&world, &told), [1, 1, 1]);
    let party = row_id(PARTY);
    let session = row_id(&second.session.to_string());
    for wrong in [
        format!(
            "INSERT INTO identity.first_pin (session_id, party_id, entries)
             VALUES ('{session}', '{party}', sha256('a'))"
        ),
        "UPDATE identity.first_pin SET entries = sha256('b')".to_owned(),
    ] {
        assert!(world.attempt(&wrong).is_err(), "{wrong}");
    }
}

// Verifies: IDN-014, IDN-029, IDN-120.
#[tokio::test(flavor = "multi_thread")]
async fn nothing_reaches_the_pin_service_without_every_condition() {
    let Recovering { world, told } = fresh().await;
    let nothing = [0, 0, 0];
    // Without the face check.
    let beginning = registered(&world).await;
    code(&world, beginning.session).await;
    let answer = set_pin(&world, beginning.session, beginning.entries()).await;
    assert!(
        matches!(answer, Err(Halt::Module(E::MoreProofNeeded { .. }))),
        "{answer:?}"
    );
    let beginning = proven(&world).await;
    let session = beginning.session;
    // Entries of another sign-in, a stranger's key, and a text that the phone did not sign.
    let other = proven(&world).await;
    refused(
        set_pin(&world, session, other.entries()).await,
        &E::ProofInvalid,
    );
    let mut stranger = beginning.entries();
    stranger.first = sealed(&PhoneKey::new(), FIRST, &beginning.content(&Entry::PinNew));
    refused(set_pin(&world, session, stranger).await, &E::ProofInvalid);
    let mut swapped = beginning.entries();
    swapped.first = sealed(
        &beginning.keys.phone_key,
        FIRST,
        &other.content(&Entry::PinNew),
    );
    refused(set_pin(&world, session, swapped).await, &E::ProofInvalid);
    // A second entry that names another first envelope.
    let mut unpaired = beginning.entries();
    unpaired.first.envelope = text(b"another-envelope");
    refused(set_pin(&world, session, unpaired).await, &E::ProofInvalid);
    // The person has a PIN, or the PIN service does not say.
    for state in [IdentityPinState::Active, IdentityPinState::Locked] {
        *world.answers.pin_says.lock().unwrap() = Some(state);
        refused(
            set_pin(&world, session, beginning.entries()).await,
            &E::ProofInvalid,
        );
    }
    *world.answers.pin_silent.lock().unwrap() = true;
    let answer = set_pin(&world, session, beginning.entries()).await;
    assert!(
        answer.is_err() && !matches!(answer, Err(Halt::Module(_))),
        "{answer:?}"
    );
    *world.answers.pin_silent.lock().unwrap() = false;
    *world.answers.pin_says.lock().unwrap() = Some(IdentityPinState::NotSet);
    // A blocked access.
    let party = row_id(PARTY);
    world.write(&format!(
        "INSERT INTO identity.access (party_id) VALUES ('{party}');
         UPDATE identity.access SET state = 'blocked', blocked_by = 'customer', reason = 'x'"
    ));
    refused(
        set_pin(&world, session, beginning.entries()).await,
        &E::AccessBlocked,
    );
    world.write("UPDATE identity.access SET state = 'open', blocked_by = NULL, reason = NULL");
    assert_eq!(stand(&world, &told), nothing);
}

// Verifies: IDN-014, IDN-003.
#[tokio::test(flavor = "multi_thread")]
async fn a_refusal_of_the_pin_service_trusts_no_phone_and_no_answer_is_repeated() {
    let Recovering { world, told } = fresh().await;
    let beginning = proven(&world).await;
    // An envelope of another person, a used one or a weak PIN: the service refuses.
    for answer in [SetAnswer::BadProof, SetAnswer::Refused] {
        *told.set_answer.lock().unwrap() = answer;
        let done = set_pin(&world, beginning.session, beginning.entries()).await;
        assert!(done.is_err(), "{done:?}");
        assert_eq!(stand(&world, &told)[..2], [0, 0]);
        assert_eq!(events(&world, "pinChanged"), "0");
    }
    // No clear answer: the mark stays, and the same entries finish, also when the service
    // says by now that there is a PIN.
    *told.set_answer.lock().unwrap() = SetAnswer::Unknown;
    let done = set_pin(&world, beginning.session, beginning.entries()).await;
    assert!(matches!(done, Err(Halt::Unknown(_))), "{done:?}");
    assert_eq!(stand(&world, &told)[..2], [0, 1]);
    *world.answers.pin_says.lock().unwrap() = Some(IdentityPinState::Active);
    *told.set_answer.lock().unwrap() = SetAnswer::Done;
    set_pin(&world, beginning.session, beginning.entries())
        .await
        .unwrap();
    assert_eq!(stand(&world, &told)[..2], [0, 1]);
    assert_eq!(events(&world, "pinChanged"), "1");
}

// Verifies: IDN-130.
#[tokio::test(flavor = "multi_thread")]
async fn a_child_gets_no_first_pin_without_the_yes_of_the_guardian() {
    let Recovering { world, told } = fresh().await;
    let guardian = guarded(&world);
    let beginning = proven(&world).await;
    for _ in 0..2 {
        refused(
            set_pin(&world, beginning.session, beginning.entries()).await,
            &E::GuardianNeeded,
        );
    }
    assert_eq!(stand(&world, &told), [1, 0, 0]);
    let evidence = yes(&world, &guardian).await;
    set_pin(&world, beginning.session, beginning.entries())
        .await
        .unwrap();
    // The child has no phone yet; the one is the guardian's.
    assert_eq!(stand(&world, &told), [1, 1, 1]);
    // The PIN service gets the signature of the guardian and judges the set itself.
    {
        let set = told.set.lock().unwrap();
        let kinds: Vec<&str> = set[0].proofs.iter().map(|p| p.kind.code()).collect();
        assert_eq!(kinds, ["number", "face", "guardian"]);
        let proof = set[0].proofs[2].proof.as_ref().unwrap();
        assert_eq!(unbase64(proof.as_str()), evidence);
    }
    // The same yes then makes the phone of the child trusted, and is used once.
    complete(&world, &beginning).await.unwrap();
    assert_eq!(stand(&world, &told), [2, 1, 1]);
}
