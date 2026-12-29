// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Floods, equal answers, the login history, and parts that do not answer.

use identity::{AddProofRequest, BlockAccessRequest, IdentityError as E, IdentityProof};
use identity::{IdentitySignInStart, IdentitySignalKind as Kind, ListSecurityEventsRequest};
use identity::{
    ListSecurityEventsResponse, RemoveDeviceRequest, SendCodeRequest, Settings, StartSignInRequest,
    op,
};
use kit_contract::{Admitted, Caller, Code, Halt, PersonalText, Token};
use kit_ids::{PartyId, SessionId};

use crate::blocking::block;
use crate::newphone::{count, register, start_by_number};
use crate::phone::{Phone, trusted};
use crate::sessions::{asked, sign_in};
use crate::world::{DEVICE, PARTY, PhoneKey, World, public};

const STRANGER: &str = "pty_01jv000000e00800000000000b";

fn keys() -> Phone {
    Phone {
        phone_key: PhoneKey::new(),
        approval_key: PhoneKey::new(),
    }
}

struct Stop(String);

impl From<kit_db::DbError> for Stop {
    fn from(error: kit_db::DbError) -> Self {
        Self(format!("{error:?}"))
    }
}

/// Begins a sign-in; false when the limit of attempts stood in the way.
async fn begins(world: &World, start: IdentitySignInStart) -> bool {
    let admitted = public::<op::StartSignIn>();
    let sign_in = &world.sign_in;
    let mut context = world.context();
    let done = context
        .transaction_boxed(kit_db::Cause::operation("identity.StartSignIn"), |tx| {
            let (admitted, start) = (&admitted, start.clone());
            Box::pin(async move {
                let request = StartSignInRequest { start };
                let answer = sign_in.start_sign_in(tx, admitted, request).await;
                answer.map(|_| ()).map_err(|refusal| {
                    Stop(format!("{:?}", kit_contract::Halted::from(refusal.pass())))
                })
            })
        })
        .await;
    match done {
        Ok(()) => true,
        Err(Stop(why)) => {
            assert!(
                why.contains("TooManyRequests") || why.contains("0009"),
                "{why}"
            );
            false
        }
    }
}

fn number(nth: u32) -> IdentitySignInStart {
    IdentitySignInStart::Phone(PersonalText::new(format!("+9997000001{nth:02}")))
}

// Verifies: IDN-120.
#[tokio::test]
async fn a_flood_of_sign_ins_is_stopped_and_a_trusted_phone_still_gets_in() {
    let world = World::new().await.settle(Settings {
        cell_usual_attempts: 1,
        cell_attempt_factor: 3,
        ..Settings::default()
    });
    trusted(&world);
    // Spread over many numbers.
    for nth in 0..3 {
        assert!(begins(&world, number(nth)).await);
    }
    assert!(!begins(&world, number(3)).await);
    // And over phones that nobody knows.
    let unknown = kit_ids::DeviceId::parse("dev_01m8qedc00e00800000000000f").unwrap();
    assert!(!begins(&world, IdentitySignInStart::DeviceId(unknown)).await);
    // The trusted phone goes on.
    let known = kit_ids::DeviceId::parse(DEVICE).unwrap();
    assert!(begins(&world, IdentitySignInStart::DeviceId(known)).await);
}

// Verifies: IDN-120.
#[tokio::test]
async fn a_flood_against_one_number_is_stopped_at_its_limit() {
    let world = World::new().await;
    for _ in 0..10 {
        assert!(begins(&world, number(1)).await);
    }
    assert!(!begins(&world, number(1)).await);
    assert!(begins(&world, number(2)).await);
}

// Verifies: IDN-120.
#[tokio::test]
async fn one_phone_that_tries_many_numbers_is_stopped() {
    let world = World::new().await.settle(Settings {
        phone_attempts: 2,
        ..Settings::default()
    });
    let phone = keys();
    for nth in 0..2 {
        let (session, _) = start_by_number(&world, &format!("+99970000020{nth}")).await;
        register(&world, session, &phone).await.unwrap();
    }
    let (session, _) = start_by_number(&world, "+999700000209").await;
    let refused = register(&world, session, &phone).await;
    let Err(Halt::Passed(passed)) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(passed.failure.code().to_string(), "WLT-0009");
}

/// Everything a public operation says before the first good proof, without its IDs.
async fn answers(world: &World, number: &str) -> Vec<String> {
    let (session, _) = start_by_number(world, number).await;
    let asking = SendCodeRequest {
        purpose: identity::IdentityCodePurpose::SignIn,
        session_id: Some(session),
        new_phone: None,
    };
    let sent = world
        .sign_in
        .send_code(&mut world.context(), &public::<op::SendCode>(), asking)
        .await;
    let code = world.answers.codes.lock().unwrap().last().cloned();
    let wrong = if code.as_deref() == Some("000000") {
        "000001"
    } else {
        "000000"
    };
    let request = AddProofRequest {
        session_id: session,
        proof: IdentityProof::SmsCode(Token::parse(wrong).unwrap()),
    };
    let proof = world
        .sign_in
        .add_proof(&mut world.context(), &public::<op::AddProof>(), request)
        .await;
    vec![format!("{}", sent.is_ok()), format!("{proof:?}")]
}

// Verifies: IDN-121.
#[tokio::test]
async fn known_unknown_and_blocked_persons_get_the_same_answers() {
    let world = World::new().await;
    trusted(&world);
    let known = answers(&world, "+999700000001").await;
    let unknown = answers(&world, "+999700000302").await;
    block(&world).await;
    let blocked = answers(&world, "+999700000303").await;
    assert_eq!(known, unknown);
    assert_eq!(known, blocked);
    let lookups = &world.answers.lookups;
    assert_eq!(lookups.load(std::sync::atomic::Ordering::SeqCst), 0);
}

async fn history(
    world: &World,
    admitted: Admitted<op::ListSecurityEvents>,
    (party, size, after): (Option<&str>, Option<u32>, Option<Token>),
) -> Result<ListSecurityEventsResponse, Halt<E>> {
    let request = ListSecurityEventsRequest {
        party_id: party.map(|party| PartyId::parse(party).unwrap()),
        from: None,
        page_size: size,
        page_token: after,
    };
    world
        .sign_in
        .list_security_events(&mut world.context(), &admitted, request)
        .await
}

fn invalid(answer: Result<ListSecurityEventsResponse, Halt<E>>) {
    let Err(Halt::Passed(passed)) = answer else {
        panic!("{answer:?}");
    };
    assert_eq!(passed.failure.code().to_string(), "WLT-0002");
}

fn own(world: &World, session: SessionId) -> Admitted<op::ListSecurityEvents> {
    let _ = world;
    asked::<op::ListSecurityEvents>(session, PARTY, &PhoneKey::new())
}

// Verifies: IDN-123.
#[tokio::test]
async fn a_person_reads_the_own_history_and_no_other() {
    let world = World::new().await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    let mine = asked::<op::ListSecurityEvents>(session, PARTY, &phone.phone_key);
    let found = history(&world, mine, (None, None, None)).await.unwrap();
    assert!(found.events.iter().any(|e| e.kind == Kind::SignedIn));
    let mine = asked::<op::ListSecurityEvents>(session, PARTY, &phone.phone_key);
    invalid(history(&world, mine, (Some(STRANGER), None, None)).await);
    // A session that does not carry the pass of this phone reads nothing.
    let other = own(&world, session);
    assert!(history(&world, other, (None, None, None)).await.is_err());
}

// Verifies: IDN-123.
#[tokio::test]
async fn staff_read_the_history_page_by_page_and_it_names_each_signal() {
    let world = World::new().await;
    trusted(&world);
    block(&world).await;
    // A refused confirmation is written with its row, by the database.
    world.write(&format!(
        "INSERT INTO identity.approval_refused (party_id, operation, reason)
         SELECT party_id, 'movement.Submit', 'content' FROM identity.access
         WHERE party_id = '{}'",
        crate::world::hex(&PartyId::parse(PARTY).unwrap().to_bytes())
    ));
    let staff = || kit_contract::testing::admitted::<op::ListSecurityEvents>(Caller::Staff);
    let mut after = None;
    let mut seen = Vec::new();
    loop {
        let page = (Some(PARTY), Some(1), after);
        let found = history(&world, staff().unwrap(), page).await.unwrap();
        assert!(found.events.len() <= 1);
        seen.extend(found.events.iter().map(|e| e.kind));
        after = found.next_page_token;
        if after.is_none() {
            break;
        }
    }
    assert_eq!(seen.first(), Some(&Kind::EvidenceRefused));
    assert!(seen.contains(&Kind::AccessBlocked), "{seen:?}");
}

// Verifies: IDN-124.
#[tokio::test]
async fn blocking_waits_for_no_limit_and_no_missing_part() {
    let world = World::new().await.settle(Settings {
        cell_usual_attempts: 0,
        number_attempts: 0,
        phone_attempts: 0,
        ..Settings::default()
    });
    trusted(&world);
    *world.answers.sim.lock().unwrap() = None;
    *world.answers.risk.lock().unwrap() = None;
    *world.answers.pin_silent.lock().unwrap() = true;
    *world.answers.guard_ends.lock().unwrap() = None;
    let request = BlockAccessRequest {
        party_id: Some(PartyId::parse(PARTY).unwrap()),
        reason_code: Code::parse("stolen").unwrap(),
        read_until: None,
    };
    let admitted = kit_contract::testing::admitted::<op::BlockAccess>(Caller::Staff).unwrap();
    let mut context = world.context();
    let answer = world
        .sign_in
        .block_access(&mut context, &admitted, request)
        .await;
    let answer = answer.unwrap();
    assert_eq!(answer.access.pin_state, None);
    assert_eq!(count(&world, "access WHERE state = 'blocked'"), "1");
}

// Verifies: IDN-124.
#[tokio::test]
async fn a_phone_is_removed_while_the_other_parts_are_silent() {
    let world = World::new().await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    *world.answers.risk.lock().unwrap() = None;
    *world.answers.pin_silent.lock().unwrap() = true;
    *world.answers.guard_ends.lock().unwrap() = None;
    let device = kit_ids::DeviceId::parse(DEVICE).unwrap();
    let request = RemoveDeviceRequest { device_id: device };
    let admitted = asked::<op::RemoveDevice>(session, PARTY, &phone.phone_key);
    let mut context = world.context();
    let answer = world
        .sign_in
        .remove_device(&mut context, &admitted, request)
        .await;
    answer.unwrap();
    assert_eq!(count(&world, "device WHERE state = 'removed'"), "1");
}

// Verifies: IDN-120.
#[tokio::test]
async fn ten_thousand_tries_from_one_phone_or_on_one_number_never_shut_out_a_trusted_phone() {
    let world = World::new().await.settle(Settings {
        cell_usual_attempts: 30,
        cell_attempt_factor: 2,
        ..Settings::default()
    });
    trusted(&world);
    let unknown = kit_ids::DeviceId::parse("dev_01m8qedc00e00800000000000f").unwrap();
    let known = kit_ids::DeviceId::parse(DEVICE).unwrap();
    // One phone that nobody knows, over and over: its own limit of 20 ends it.
    let mut passed = 0_u32;
    for _ in 0..3_333 {
        passed += u32::from(begins(&world, IdentitySignInStart::DeviceId(unknown)).await);
    }
    assert_eq!(passed, 20);
    // One number, from whoever it may be: its limit of 10.
    let mut passed = 0_u32;
    for _ in 0..3_333 {
        passed += u32::from(begins(&world, number(1)).await);
    }
    assert_eq!(passed, 10);
    // Many numbers: what is left of the 60 of the cell, and nothing more.
    let mut passed = 0_u32;
    for nth in 0..3_334_u32 {
        let start = IdentitySignInStart::Phone(PersonalText::new(format!("+99970{nth:07}")));
        passed += u32::from(begins(&world, start).await);
    }
    assert_eq!(passed, 30);
    assert!(begins(&world, IdentitySignInStart::DeviceId(known)).await);
}

/// The operations that set, try or give a PIN, a code, a key or a token of a customer.
const SECRETS: [&str; 12] = [
    "StartSignIn",
    "AddProof",
    "CompleteSignIn",
    "SendCode",
    "RenewToken",
    "UnlockSession",
    "RegisterDevice",
    "SetPin",
    "ChangePin",
    "AddPasskey",
    "CreatePayerCode",
    "VerifyUssdPin",
];

// Verifies: IDN-104.
#[test]
fn neither_staff_nor_an_agent_reaches_a_secret_of_a_customer() {
    for name in SECRETS {
        let found = identity::OPERATIONS.iter().find(|o| o.name == name);
        let access = found
            .unwrap_or_else(|| panic!("no operation {name}"))
            .access;
        assert!(
            access
                .iter()
                .all(|a| !matches!(a.caller, Caller::Staff | Caller::Agent)),
            "{name}"
        );
    }
}
