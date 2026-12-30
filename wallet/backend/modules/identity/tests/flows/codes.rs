// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A sign-in by phone number: codes, their limits and what is still missing.

use identity::{AddProofRequest, CompleteSignInRequest, IdentityCodePurpose, IdentityError as E};
use identity::{IdentityProof, IdentityProofKind as Kind, IdentitySignInStart, SendCodeRequest};
use identity::{SendCodeResponse, Sim, op};
use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Declared, Halt, PersonalText, Token, UuidText};
use kit_ids::SessionId;

use crate::world::{World, public};

const NUMBER: &str = "+99955500101";

pub(crate) async fn by_number(world: &World) -> SessionId {
    let number = PersonalText::new(NUMBER.to_owned());
    world
        .start(IdentitySignInStart::Phone(number))
        .await
        .session_id
}

pub(crate) async fn send(world: &World, session: SessionId) -> Result<SendCodeResponse, Halt<E>> {
    let request = SendCodeRequest {
        purpose: IdentityCodePurpose::SignIn,
        session_id: Some(session),
        new_phone: None,
    };
    let admitted = public::<op::SendCode>();
    world
        .sign_in
        .send_code(&mut world.context(), &admitted, request)
        .await
}

async fn enter(world: &World, session: SessionId, code: &str) -> Result<Vec<Kind>, Halt<E>> {
    let request = AddProofRequest {
        session_id: session,
        proof: IdentityProof::SmsCode(Token::parse(code).unwrap()),
    };
    let admitted = public::<op::AddProof>();
    let answer = world
        .sign_in
        .add_proof(&mut world.context(), &admitted, request)
        .await?;
    Ok(answer.progress.proofs.iter().map(|p| p.kind).collect())
}

fn last_code(world: &World) -> String {
    world.answers.codes.lock().unwrap().last().unwrap().clone()
}

fn wrong(code: &str) -> &'static str {
    if code == "000000" { "000001" } else { "000000" }
}

fn refused<T: std::fmt::Debug>(answer: Result<T, Halt<E>>, error: &E) {
    match answer {
        Err(Halt::Module(found)) => assert_eq!(found, *error),
        other => panic!("{other:?}"),
    }
}

// Verifies: IDN-022, IDN-032.
#[tokio::test]
async fn a_code_counts_once_and_only_as_number() {
    let world = World::new().await;
    let session = by_number(&world).await;
    send(&world, session).await.unwrap();
    let code = last_code(&world);
    assert_eq!(enter(&world, session, &code).await.unwrap(), [Kind::Number]);
    refused(enter(&world, session, &code).await, &E::SmsCodeWrong);
}

// Verifies: IDN-022.
#[tokio::test(flavor = "multi_thread")]
async fn a_repeat_of_an_old_request_never_brings_its_code_back() {
    let world = World::new().await;
    let session = by_number(&world).await;
    let ask = |admitted| {
        let request = SendCodeRequest {
            purpose: IdentityCodePurpose::SignIn,
            session_id: Some(session),
            new_phone: None,
        };
        let world = &world;
        async move {
            let mut context = world.context();
            world
                .sign_in
                .send_code(&mut context, admitted, request)
                .await
        }
    };
    let first = public::<op::SendCode>();
    ask(&first).await.unwrap();
    let old = last_code(&world);
    let other = Ask::new(op::SendCode::OPERATION, Caller::Public).unwrap();
    let key = UuidText::parse("01890000-0000-7000-8000-0000000000ff").unwrap();
    let other = Admitted::check(&other.call().unwrap().with_key(key)).unwrap();
    ask(&other).await.unwrap();
    assert_ne!(last_code(&world), old);
    assert!(ask(&first).await.is_err());
    assert_ne!(last_code(&world), old);
    enter(&world, session, &old).await.unwrap_err();
}

// Verifies: IDN-022.
#[tokio::test]
async fn a_code_is_void_after_three_wrong_entries() {
    let world = World::new().await;
    let session = by_number(&world).await;
    send(&world, session).await.unwrap();
    let code = last_code(&world);
    for _ in 0..3 {
        refused(enter(&world, session, wrong(&code)).await, &E::SmsCodeWrong);
    }
    refused(enter(&world, session, &code).await, &E::SmsCodeWrong);
}

// Verifies: IDN-022.
#[tokio::test]
async fn a_code_of_another_sign_in_does_not_count() {
    let world = World::new().await;
    let first = by_number(&world).await;
    send(&world, first).await.unwrap();
    let code = last_code(&world);
    let second = by_number(&world).await;
    refused(enter(&world, second, &code).await, &E::SmsCodeWrong);
}

#[tokio::test]
async fn codes_for_one_number_are_limited_over_all_sign_ins() {
    let world = World::new().await;
    // Starting counts too: one sign-in and nine codes are the ten of the hour.
    let session = by_number(&world).await;
    for _ in 0..9 {
        send(&world, session).await.unwrap();
    }
    assert!(matches!(send(&world, session).await, Err(Halt::Passed(_))));
    assert_eq!(world.answers.codes.lock().unwrap().len(), 9);
}

// Verifies: IDN-023.
// Example: IDN-023/a.
#[tokio::test]
async fn a_changed_or_unknown_sim_gets_no_code() {
    let world = World::new().await;
    let session = by_number(&world).await;
    *world.answers.sim.lock().unwrap() = Some(Sim {
        changed_at: Some(world.now()),
    });
    refused(send(&world, session).await, &E::SmsCodeNotAccepted);
    *world.answers.sim.lock().unwrap() = None;
    refused(send(&world, session).await, &E::SmsCodeNotAccepted);
    assert!(world.answers.codes.lock().unwrap().is_empty());
}

// Verifies: IDN-031.
// Example: IDN-031/a.
#[tokio::test]
async fn a_number_and_a_code_give_no_token_and_no_pin_is_asked() {
    let world = World::new().await;
    let session = by_number(&world).await;
    send(&world, session).await.unwrap();
    enter(&world, session, &last_code(&world)).await.unwrap();
    let request = CompleteSignInRequest {
        session_id: session,
        confirmation: None,
        passkey: None,
        replaced_device_id: None,
    };
    let admitted = public::<op::CompleteSignIn>();
    let answer = world
        .sign_in
        .complete_sign_in(&mut world.context(), &admitted, request)
        .await;
    let Err(Halt::Module(E::MoreProofNeeded { kinds })) = answer else {
        panic!("{answer:?}");
    };
    assert!(kinds.iter().all(|kind| kind.as_str() != "pin"));
    let tokens = &world.answers.tokens;
    assert_eq!(tokens.load(std::sync::atomic::Ordering::SeqCst), 0);
}
