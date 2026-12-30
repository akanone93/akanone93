// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A confirmation of one operation: every attack is refused, and an approval is used once.

use identity::{GetEvidenceRequest, IdentityConfirmation, IdentityError as E, IdentityLevel, op};
use identity::{IdentityPlanned, IdentityPlannedChange, PrepareApprovalRequest};
use identity::{PrepareApprovalResponse, VerifyApprovalRequest, VerifyApprovalResponse};
use kit_contract::testing::admitted;
use kit_contract::{Admitted, Base64, Call, Code, Halt, Module, Principal, UuidText};
use kit_ids::{CellId, MovementId, PartyId, SessionId};
use proofs::{Object, PhoneSignature, SignedBytes, Value, Word};

use crate::phone::{Phone, base64, trusted};
use crate::sessions::{asked, sign_in};
use crate::world::{CELL, DEVICE, PARTY, PhoneKey, World, cell, shown};

pub(crate) async fn ready() -> (World, Phone, SessionId) {
    let world = World::new().await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    (world, phone, session)
}

pub(crate) async fn prepare(
    world: &World,
    phone: &Phone,
    session: SessionId,
    operation: &str,
) -> Result<PrepareApprovalResponse, Halt<E>> {
    let admitted = asked::<op::PrepareApproval>(session, PARTY, &phone.phone_key);
    let change = IdentityPlannedChange {
        operation: Code::parse(operation).unwrap(),
        request: b64(b"{}"),
    };
    let request = PrepareApprovalRequest {
        planned: IdentityPlanned::Change(change),
    };
    let mut context = world.context();
    let sign_in = &world.sign_in;
    sign_in
        .prepare_approval(&mut context, &admitted, request)
        .await
}

pub(crate) fn content_of(prepared: &PrepareApprovalResponse) -> Vec<u8> {
    let text = prepared.content.as_str();
    crate::phone::decode(text)
}

/// The evidence of a finger on the phone with this key.
pub(crate) fn signed(key: &PhoneKey, content: &[u8]) -> IdentityConfirmation {
    let shown = shown();
    let bytes = SignedBytes::new(&cell(), content, shown.as_bytes());
    let signature: [u8; 64] = key.sign(bytes.as_bytes()).try_into().unwrap();
    let thumbprint = key.thumbprint();
    let mut object = Object::new();
    for (name, value) in [
        ("method", "signature".to_owned()),
        ("content", String::from_utf8(content.to_vec()).unwrap()),
        ("shown", shown),
        ("challenge", Word::write(&bytes.challenge())),
        ("signature", Word::write(&PhoneSignature::from(signature))),
        ("key", thumbprint),
        ("device", DEVICE.to_owned()),
    ] {
        object.put(name, Value::Text(value)).unwrap();
    }
    IdentityConfirmation::Evidence(b64(object.write().as_bytes()))
}

pub(crate) fn request(
    operation: &str,
    content: &[u8],
    confirmations: Vec<IdentityConfirmation>,
    action: u8,
) -> VerifyApprovalRequest {
    let level = if operation == "movement.Reverse" {
        IdentityLevel::ApprovePlus
    } else {
        IdentityLevel::Approve
    };
    let action = format!("0190a000-0000-7000-8000-0000000000{action:02}");
    VerifyApprovalRequest {
        operation: Code::parse(operation).unwrap(),
        action_key: UuidText::parse(&action).unwrap(),
        party_id: PartyId::parse(PARTY).unwrap(),
        content: b64(content),
        level,
        confirmations,
        approval_id: None,
        movement_id: Some(movement()),
    }
}

fn movement() -> MovementId {
    MovementId::parse("mov_01jv000000e00800000000000b").unwrap()
}

fn engine(world: &World) -> Admitted<op::VerifyApproval> {
    let cell = CellId::parse(CELL).unwrap();
    let principal = Principal::module(cell, Module::Movement, "movement.Submit").unwrap();
    let later = world.now().unix_millis() + 30_000;
    let deadline = kit_ids::Instant::from_unix_millis(later).unwrap();
    let key = UuidText::parse("0190a000-0000-7000-8000-0000000000ff").unwrap();
    Admitted::check(&Call::new(principal, deadline).with_key(key)).unwrap()
}

pub(crate) async fn verify(
    world: &World,
    request: VerifyApprovalRequest,
) -> Result<VerifyApprovalResponse, Halt<E>> {
    let mut context = world.context();
    let admitted = engine(world);
    let sign_in = &world.sign_in;
    sign_in
        .verify_approval(&mut context, &admitted, request)
        .await
}

fn code<T: std::fmt::Debug>(answer: Result<T, Halt<E>>) -> String {
    let shown = format!("{:?}", answer.unwrap_err());
    let at = shown.find("WLT-").unwrap_or(0);
    shown.chars().skip(at).take(8).collect()
}

fn count(world: &World, what: &str) -> String {
    world
        .db
        .ask(&format!("SELECT count(*) FROM identity.{what}"))
}

async fn evidence(world: &World, approval: kit_ids::ApprovalId) -> Result<usize, String> {
    let admitted = admitted::<op::GetEvidence>(kit_contract::Caller::System).unwrap();
    let request = GetEvidenceRequest {
        approval_id: approval,
        movement_id: movement(),
    };
    let mut context = world.context();
    let found = world
        .sign_in
        .get_evidence(&mut context, &admitted, request)
        .await;
    match found {
        Ok(found) => Ok(found.evidence.len()),
        Err(refused) => Err(code::<()>(Err(refused))),
    }
}

// Verifies: IDN-073, IDN-074, IDN-077, IDN-078.
// Verifies: PLT-012.
// Example: IDN-073/a.
// Example: IDN-078/a.
#[tokio::test(flavor = "multi_thread")]
async fn an_approval_is_used_once_and_its_evidence_stays_closed_without_the_purpose() {
    let (world, phone, session) = ready().await;
    let prepared = prepare(&world, &phone, session, "movement.Submit").await;
    let content = content_of(&prepared.unwrap());
    let one = |action| {
        let proof = signed(&phone.approval_key, &content);
        request("movement.Submit", &content, vec![proof], action)
    };
    let (first, second) = tokio::join!(verify(&world, one(1)), verify(&world, one(2)));
    let (used, late, action) = match (first, second) {
        (Ok(used), late) => (used, late, 1),
        (late, Ok(used)) => (used, late, 2),
        (first, second) => panic!("{first:?} {second:?}"),
    };
    assert_eq!(code(late), "WLT-1391");
    assert_eq!(count(&world, "evidence"), "1");
    let repeat = verify(&world, one(action)).await.unwrap();
    assert_eq!(repeat.evidence_hash, used.evidence_hash);

    // Kept for this movement, but no call carries the purpose `permit`: nothing is read.
    let open = "evidence WHERE open_for IS NOT NULL";
    assert_eq!(count(&world, open), "1");
    let read = evidence(&world, used.approval_id).await;
    assert_eq!(read, Err("WLT-0005".to_owned()));
    assert_eq!(count(&world, "evidence_read"), "0");
    let mut ctx = world.context();
    let told = world.sign_in.movement_closed(&mut ctx, movement());
    told.await.unwrap();
    assert_eq!(count(&world, open), "0");

    // What is stored stays, also for the role of the module.
    for (statement, expected) in [
        (
            "UPDATE identity.approval SET expires_at = now()",
            "42501: permission denied for table approval",
        ),
        (
            "DELETE FROM identity.approval_state",
            "42501: permission denied for table approval_state",
        ),
        (
            "UPDATE identity.evidence SET person_copy = watch_copy",
            "WC003: evidence is fixed",
        ),
        (
            "INSERT INTO identity.approval_state (approval_id, state)
             SELECT id, 'open' FROM identity.approval",
            "WC003: state of an approval refused",
        ),
    ] {
        let answer = world.attempt(statement).unwrap_err();
        assert!(answer.contains(expected), "{statement}: {answer}");
    }
}

// Verifies: IDN-070, IDN-072, PRF-004, PRF-020.
// Example: IDN-072/a.
#[tokio::test(flavor = "multi_thread")]
async fn every_failed_check_has_one_answer_and_changes_nothing() {
    let (world, phone, session) = ready().await;
    let prepared = prepare(&world, &phone, session, "movement.Submit").await;
    let content = content_of(&prepared.unwrap());
    let other = prepare(&world, &phone, session, "movement.Submit").await;
    let other = content_of(&other.unwrap());
    let good = || signed(&phone.approval_key, &content);
    let changed = String::from_utf8(content.clone()).unwrap();
    let changed = changed.replace("balance_print", "cash_out").into_bytes();
    let stranger = PhoneKey::new();
    let submit = "movement.Submit";
    let mut foreign = request(submit, &content, vec![good()], 1);
    foreign.party_id = PartyId::parse("pty_01jv000000e00800000000000b").unwrap();
    let attacks = [
        request("movement.Resolve", &content, vec![good()], 1),
        request("wallets.Close", &content, vec![good()], 1),
        request(submit, &other, vec![good()], 1),
        request(
            submit,
            &changed,
            vec![signed(&phone.approval_key, &changed)],
            1,
        ),
        request(submit, &content, vec![signed(&stranger, &content)], 1),
        request(
            submit,
            &content,
            vec![signed(&phone.phone_key, &content)],
            1,
        ),
        request(submit, &content, Vec::new(), 1),
        foreign,
    ];
    let number = attacks.len();
    for (at, attack) in attacks.into_iter().enumerate() {
        assert_eq!(
            code(verify(&world, attack).await),
            "WLT-0012",
            "attack {at}"
        );
    }
    assert_eq!(count(&world, "approval_refused"), number.to_string());
    assert_eq!(count(&world, "evidence"), "0");
    assert_eq!(count(&world, "approval_state WHERE state <> 'open'"), "0");
    let undeclared = prepare(&world, &phone, session, "movement.Unknown").await;
    assert_eq!(code(undeclared), "WLT-0002");
}

// Verifies: IDN-071, IDN-073.
#[tokio::test(flavor = "multi_thread")]
async fn one_proof_twice_is_not_two_and_a_block_ends_what_waits() {
    let (world, phone, session) = ready().await;
    let prepared = prepare(&world, &phone, session, "movement.Reverse").await;
    let content = content_of(&prepared.unwrap());
    let good = || signed(&phone.approval_key, &content);
    for confirmations in [vec![good()], vec![good(), good()]] {
        let asked = request("movement.Reverse", &content, confirmations, 1);
        assert_eq!(code(verify(&world, asked).await), "WLT-1376");
    }
    assert_eq!(count(&world, "evidence"), "0");
    assert_eq!(count(&world, "approval_state WHERE state = 'partial'"), "1");

    world.write("UPDATE identity.access SET state = 'blocked', blocked_by = 'staff'");
    assert_eq!(
        count(&world, "approval_state WHERE state = 'cancelled'"),
        "1"
    );
    // With good proofs the blocked person is told so (`IDN-056`); with a bad one the answer is
    // that of every failed check (`IDN-072`), so that no one learns of the block without one.
    let stranger = PhoneKey::new();
    let bad = request(
        "movement.Reverse",
        &content,
        vec![signed(&stranger, &content)],
        1,
    );
    assert_eq!(code(verify(&world, bad).await), "WLT-0012");
    let after = request("movement.Reverse", &content, vec![good()], 1);
    assert_eq!(code(verify(&world, after).await), "WLT-1430");
    world.write("UPDATE identity.access SET state = 'open'");
    let again = request("movement.Reverse", &content, vec![good()], 1);
    assert_eq!(code(verify(&world, again).await), "WLT-0012");
}

fn b64(bytes: &[u8]) -> Base64 {
    Base64::parse(&base64(bytes)).unwrap()
}
