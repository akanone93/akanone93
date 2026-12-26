// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The yes of the guardian of a child: nothing without it, and none that does not hold now.

use identity::{AnswerApprovalRequest, CompleteSignInRequest, CompleteSignInResponse};
use identity::{IdentityAnswer, IdentityConfirmation, IdentityError as E, IdentityLevel};
use identity::{IdentityQuestion, IdentityQuestionKind, IdentityRecoveryState as State, Settings};
use identity::{ListOpenApprovalsRequest, VerifyApprovalRequest, op};
use kit_contract::{Admitted, Call, Code, Halt, Module, Principal, UuidText};
use kit_ids::{CellId, PartyId, SessionId};
use proofs::{Object, PhoneSignature, SignedBytes, Value, Word};

use crate::newphone::{Joining, NUMBER, add_proof, code, face, register, sealed, start_by_number};
use crate::phone::{Phone, base64, decode, row_id, trusted};
use crate::recovery_done::{complete, entries, ready};
use crate::recovery_person::OTHER;
use crate::recovery_pin::{Recovering, recovering};
use crate::sessions::asked;
use crate::world::{CELL, PARTY, PhoneKey, World, cell, public, shown};

const GUARDIAN_PHONE: &str = "dev_01m8qedc00e008000000000009";
const GUARDIAN_SESSION: &str = "ses_01m8qedc00e008000000000009";

pub(crate) type Doubled = World<crate::recovery_pin::PinDouble>;

/// A child with a trusted phone, and a guardian with another one and a session on it.
async fn family() -> (Recovering, Phone, Phone) {
    let family = recovering(Settings::default()).await;
    let child = trusted(&family.world);
    let guardian = guarded(&family.world);
    (family, child, guardian)
}

/// The guardian of the person of the tests, with a trusted phone and a session on it.
pub(crate) fn guarded(world: &Doubled) -> Phone {
    let guardian = Phone {
        phone_key: PhoneKey::new(),
        approval_key: PhoneKey::new(),
    };
    let (party, phone_row) = (row_id(OTHER), row_id(GUARDIAN_PHONE));
    world.write(&format!(
        "INSERT INTO identity.access (party_id) VALUES ('{party}');
         INSERT INTO identity.device (id, party_id) VALUES ('{phone_row}', '{party}')"
    ));
    for (kind, key, proof) in [
        ("phone", &guardian.phone_key, "'proof'"),
        ("approval", &guardian.approval_key, "NULL"),
    ] {
        let public = crate::world::hex(&key.public());
        world.write(&format!(
            "INSERT INTO identity.device_key (thumbprint, public_key, kind, device_id, party_id,
             hardware_proof, enrolment) VALUES ('{}', decode('{public}', 'hex'), '{kind}',
             '{phone_row}', '{party}', {proof}, 'enrolment')",
            key.thumbprint()
        ));
    }
    let session = row_id(GUARDIAN_SESSION);
    world.write(&format!(
        "UPDATE identity.device_key SET guard_state = 'entered' WHERE party_id = '{party}';
         UPDATE identity.device SET state = 'trusted', trusted_at = now(),
             trust_basis = '{{branch,pin}}' WHERE id = '{phone_row}';
         INSERT INTO identity.session (id, party_id, device_id, channel, path, state, expires_at)
         VALUES ('{session}', '{party}', '{phone_row}', 'app', 'known_device', 'starting',
             now() + interval '30 days');
         UPDATE identity.session SET state = 'active', key = '{}', way = 'device',
             signed_in_at = now(), sign_in_evidence = 'e', last_token_at = now()
             WHERE id = '{session}';
         INSERT INTO identity.guardian (party_id, guardian_id) VALUES ('{}', '{party}')",
        guardian.phone_key.thumbprint(),
        row_id(PARTY)
    ));
    guardian
}

async fn questions(world: &Doubled, guardian: &Phone) -> Vec<IdentityQuestion> {
    let session = SessionId::parse(GUARDIAN_SESSION).unwrap();
    let admitted = asked::<op::ListOpenApprovals>(session, OTHER, &guardian.phone_key);
    let request = ListOpenApprovalsRequest {
        page_size: None,
        page_token: None,
    };
    let mut ctx = world.context();
    let listed = world
        .sign_in
        .list_open_approvals(&mut ctx, &admitted, request)
        .await;
    listed.unwrap().questions
}

/// The evidence of a finger on the named phone over this content.
fn signed(key: &PhoneKey, device: &str, content: &[u8]) -> (Vec<u8>, IdentityConfirmation) {
    let shown = shown();
    let bytes = SignedBytes::new(&cell(), content, shown.as_bytes());
    let signature: [u8; 64] = key.sign(bytes.as_bytes()).try_into().unwrap();
    let mut object = Object::new();
    for (name, value) in [
        ("method", "signature".to_owned()),
        ("content", String::from_utf8(content.to_vec()).unwrap()),
        ("shown", shown),
        ("challenge", Word::write(&bytes.challenge())),
        ("signature", Word::write(&PhoneSignature::from(signature))),
        ("key", key.thumbprint()),
        ("device", device.to_owned()),
    ] {
        object.put(name, Value::Text(value)).unwrap();
    }
    let text = object.write();
    let sent = IdentityConfirmation::Evidence(
        kit_contract::Base64::parse(&base64(text.as_bytes())).unwrap(),
    );
    (text.into_bytes(), sent)
}

/// The signature of a question handed in, as the app of this person sends it.
async fn hand_in(
    world: &Doubled,
    party: &str,
    content: &[u8],
    confirmation: &IdentityConfirmation,
) -> Result<(), Halt<E>> {
    let cell = CellId::parse(CELL).unwrap();
    let operation = "identity.AnswerApproval";
    let principal = Principal::module(cell, Module::Identity, operation).unwrap();
    let later = world.now().unix_millis() + 30_000;
    let deadline = kit_ids::Instant::from_unix_millis(later).unwrap();
    let key = UuidText::parse("0190a000-0000-7000-8000-0000000000fe").unwrap();
    let admitted: Admitted<op::VerifyApproval> =
        Admitted::check(&Call::new(principal, deadline).with_key(key)).unwrap();
    let request = VerifyApprovalRequest {
        operation: Code::parse(operation).unwrap(),
        action_key: UuidText::parse("0190a000-0000-7000-8000-0000000000fd").unwrap(),
        party_id: PartyId::parse(party).unwrap(),
        content: kit_contract::Base64::parse(&base64(content)).unwrap(),
        level: IdentityLevel::Approve,
        confirmations: vec![confirmation.clone()],
        approval_id: None,
        movement_id: None,
    };
    let mut ctx = world.context();
    let done = world
        .sign_in
        .verify_approval(&mut ctx, &admitted, request)
        .await;
    done.map(drop)
}

/// The guardian reads the newest question, signs it and allows. The evidence is returned.
pub(crate) async fn yes(world: &Doubled, guardian: &Phone) -> Vec<u8> {
    let question = questions(world, guardian).await.remove(0);
    let content = decode(question.content.as_str());
    let (evidence, sent) = signed(&guardian.approval_key, GUARDIAN_PHONE, &content);
    hand_in(world, OTHER, &content, &sent).await.unwrap();
    let session = SessionId::parse(GUARDIAN_SESSION).unwrap();
    let admitted = asked::<op::AnswerApproval>(session, OTHER, &guardian.phone_key);
    let request = AnswerApprovalRequest {
        approval_id: question.approval_id,
        answer: IdentityAnswer::Allow,
        web_number: None,
    };
    let mut ctx = world.context();
    world
        .sign_in
        .answer_approval(&mut ctx, &admitted, request)
        .await
        .unwrap();
    evidence
}

fn asked_count(world: &Doubled) -> String {
    world
        .db
        .ask("SELECT count(*) FROM identity.guardian_question")
}

fn needs_guardian<T: core::fmt::Debug>(answer: &Result<T, Halt<E>>) {
    assert!(
        matches!(answer, Err(Halt::Module(E::GuardianNeeded))),
        "{answer:?}"
    );
}

// Verifies: IDN-130.
#[tokio::test(flavor = "multi_thread")]
async fn a_recovery_of_a_child_waits_for_the_yes_of_this_guardian() {
    let (family, child, guardian) = family().await;
    let Recovering { world, told } = family;
    let id = ready(&world, &child).await;
    needs_guardian(&complete(&world, id, entries(&child.phone_key)).await);
    needs_guardian(&complete(&world, id, entries(&child.phone_key)).await);
    assert!(told.set.lock().unwrap().is_empty());
    assert_eq!(asked_count(&world), "1");
    let open = questions(&world, &guardian).await;
    assert_eq!(open[0].kind, IdentityQuestionKind::Guardian);
    assert_eq!(open[0].asked_for, PartyId::parse(PARTY).unwrap());
    // Neither the child nor a stranger to the question can say the yes.
    let content = decode(open[0].content.as_str());
    let (_, own) = signed(&child.approval_key, crate::world::DEVICE, &content);
    assert!(hand_in(&world, PARTY, &content, &own).await.is_err());
    assert!(hand_in(&world, OTHER, &content, &own).await.is_err());
    needs_guardian(&complete(&world, id, entries(&child.phone_key)).await);
    let evidence = yes(&world, &guardian).await;
    let done = complete(&world, id, entries(&child.phone_key))
        .await
        .unwrap();
    assert_eq!(done.state, State::Completed);
    let set = told.set.lock().unwrap();
    let proof = set[0].proofs.last().unwrap();
    assert_eq!(proof.kind.code(), "guardian");
    assert_eq!(decode(proof.proof.as_ref().unwrap().as_str()), evidence);
    let used = "SELECT count(*) FROM identity.approval_state AS s JOIN identity.guardian_question
                AS q ON q.approval_id = s.approval_id WHERE s.state = 'used'";
    assert_eq!(world.db.ask(used), "1");
}

// Verifies: IDN-130.
#[tokio::test(flavor = "multi_thread")]
async fn a_yes_of_a_guardian_who_ended_or_lost_the_phone_counts_no_more() {
    let (family, child, guardian) = family().await;
    let Recovering { world, told } = family;
    let id = ready(&world, &child).await;
    needs_guardian(&complete(&world, id, entries(&child.phone_key)).await);
    yes(&world, &guardian).await;
    // The phone of the guardian is blocked: the yes falls, and the guardian is asked again.
    world.write(&format!(
        "UPDATE identity.device SET state = 'blocked' WHERE id = '{}'",
        row_id(GUARDIAN_PHONE)
    ));
    needs_guardian(&complete(&world, id, entries(&child.phone_key)).await);
    assert_eq!(asked_count(&world), "2");
    // A guardian whose access is closed is not asked, and no yes of before counts.
    world.write(&format!(
        "UPDATE identity.access SET state = 'blocked', blocked_by = 'customer',
         reason = 'x' WHERE party_id = '{}'",
        row_id(OTHER)
    ));
    needs_guardian(&complete(&world, id, entries(&child.phone_key)).await);
    assert_eq!(asked_count(&world), "2");
    assert!(told.set.lock().unwrap().is_empty());
}

async fn new_phone(world: &Doubled) -> Joining {
    let (session, _) = start_by_number(world, NUMBER).await;
    let keys = Phone {
        phone_key: PhoneKey::new(),
        approval_key: PhoneKey::new(),
    };
    let registered = register(world, session, &keys).await.unwrap();
    code(world, session).await;
    add_proof(world, session, face()).await.unwrap();
    Joining {
        session,
        keys,
        registered,
    }
}

async fn finish(world: &Doubled, joining: &Joining) -> Result<CompleteSignInResponse, Halt<E>> {
    let request = CompleteSignInRequest {
        session_id: joining.session,
        confirmation: Some(sealed(joining)),
        passkey: None,
        replaced_device_id: None,
    };
    let admitted = public::<op::CompleteSignIn>();
    world
        .sign_in
        .complete_sign_in(&mut world.context(), &admitted, request)
        .await
}

// Verifies: IDN-130.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_phone_of_a_child_stands_on_one_yes_for_its_own_keys() {
    let (family, _child, guardian) = family().await;
    let Recovering { world, told } = family;
    let first = new_phone(&world).await;
    needs_guardian(&finish(&world, &first).await);
    // No PIN is compared before the yes.
    assert!(told.checked.lock().unwrap().is_empty());
    yes(&world, &guardian).await;
    // The yes names the keys of the first phone: another phone asks again.
    let other = new_phone(&world).await;
    needs_guardian(&finish(&world, &other).await);
    assert_eq!(asked_count(&world), "2");
    finish(&world, &first).await.unwrap();
    let kinds = |at: usize| {
        let checked = told.checked.lock().unwrap();
        checked[at].proofs.last().unwrap().kind.code()
    };
    assert_eq!(kinds(0), "guardian");
    let trusted = format!(
        "SELECT count(*) FROM identity.device WHERE party_id = '{}' AND state = 'trusted'",
        row_id(PARTY)
    );
    assert_eq!(world.db.ask(&trusted), "2");
}

// Verifies: IDN-130.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_takes_no_yes_that_is_no_yes() {
    let (family, child, guardian) = family().await;
    let world = family.world;
    let id = ready(&world, &child).await;
    needs_guardian(&complete(&world, id, entries(&child.phone_key)).await);
    let asked = questions(&world, &guardian).await.remove(0);
    let third = row_id("pty_01jv000000e00800000000000c");
    let approval = row_id(&asked.approval_id.to_string());
    // The role of the module: nobody but the guardian is noted as asked, and a use without the
    // signature of a phone of the guardian opens no phone.
    for statement in [
        format!(
            "INSERT INTO identity.approval (id, reference, kind, subject, party_id, level,
             content, content_hash, expires_at) VALUES (gen_random_uuid(), 'forged', 'request',
             'guardian', '{third}', 'approve', 'c', sha256('c'), now() + interval '1 day');
             INSERT INTO identity.guardian_question (approval_id, child_id, phone_key)
             SELECT id, '{}', '{}' FROM identity.approval WHERE reference = 'forged'",
            row_id(PARTY),
            child.phone_key.thumbprint()
        ),
        format!(
            "INSERT INTO identity.approval_state (approval_id, state) VALUES ('{approval}', 'used');
             INSERT INTO identity.evidence (approval_id, operation, action_key, methods, level,
             evidence_hash, person_copy, watch_copy) VALUES ('{approval}',
             'identity.CompleteRecovery', '{}', '{{approval_key}}', 'approve', sha256('c'),
             decode(repeat('00', 40), 'hex'), decode(repeat('00', 90), 'hex'));
             UPDATE identity.recovery SET state = 'completed' WHERE state = 'ready'",
            row_id(crate::world::DEVICE)
        ),
    ] {
        let refused = world.attempt(&statement).unwrap_err();
        assert!(refused.contains("WC003"), "{refused}");
    }
}
