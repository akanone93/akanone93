// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Blocking, acting for others, the change of the number and of the PIN.

use aws_lc_rs::hmac;
use identity::{ChangePhoneRequest, ChangePinRequest, IdentityError as E, IdentityPinEntries};
use identity::{IdentityAsked, IdentityPlanned, IdentityPlannedChange, IdentityRole};
use identity::{IdentityCodePurpose, IdentitySealedPin, PrepareApprovalRequest};
use identity::{PrepareApprovalResponse, RequestSecondProofRequest, SendCodeRequest};
use identity::{SwitchRoleRequest, SwitchRoleResponse, op};
use kit_contract::{Admitted, Approved, Assurance, Base64, Call, Caller, Code, Declared, Device};
use kit_contract::{EntityRef, Halt};
use kit_contract::{Hash, PersonalText, Principal, Session, Strength, Token, UuidText};
use kit_errors::GeneralError;
use kit_ids::{ApprovalId, Instant, PartyId, SessionId};
use pin_fake::PinFake;
use proofs::{PersonKey, SignedBytes};

use crate::newphone::{count, module_error};
use crate::phone::{Phone, trusted};
use crate::sessions::{asked, renew, sign_in};
use crate::world::{CELL, DEVICE, PARTY, PhoneKey, World, cell, hex, shown};

const SHOP: &str = "mer_01jv000000e00800000000000b";
const ENVELOPE: &[u8] = b"sealed";

fn b64(bytes: &[u8]) -> Base64 {
    crate::pin::text(bytes)
}

fn refused<T: core::fmt::Debug>(answer: Result<T, Halt<E>>) -> GeneralError {
    let halt = answer.unwrap_err();
    let shown = format!("{halt:?}");
    for (error, code) in [
        (GeneralError::NotAllowed, "WLT-0005"),
        (GeneralError::ApprovalRequired, "WLT-0012"),
        (GeneralError::KeyReused, "WLT-0007"),
    ] {
        if shown.contains(code) {
            return error;
        }
    }
    panic!("not a general refusal: {shown}")
}

async fn switch(
    world: &World,
    phone: &Phone,
    session: SessionId,
    role: IdentityRole,
) -> Result<SwitchRoleResponse, Halt<E>> {
    let admitted = asked::<op::SwitchRole>(session, PARTY, &phone.phone_key);
    let request = SwitchRoleRequest {
        role,
        acting_for: Some(EntityRef::parse(SHOP).unwrap()),
    };
    let mut context = world.context();
    world
        .sign_in
        .switch_role(&mut context, &admitted, request)
        .await
}

async fn prepare(
    world: &World,
    phone: &Phone,
    session: SessionId,
    operation: &str,
) -> Result<PrepareApprovalResponse, Halt<E>> {
    let admitted = asked::<op::PrepareApproval>(session, PARTY, &phone.phone_key);
    let request = PrepareApprovalRequest {
        planned: IdentityPlanned::Change(IdentityPlannedChange {
            operation: Code::parse(operation).unwrap(),
            request: b64(b"{}"),
        }),
    };
    let mut context = world.context();
    let sign_in = &world.sign_in;
    sign_in
        .prepare_approval(&mut context, &admitted, request)
        .await
}

fn running(world: &World, more: &str) -> String {
    count(world, &format!("session WHERE state <> 'ended'{more}"))
}

// Verifies: IDN-056.
// Verifies: IDN-124.
#[tokio::test]
async fn a_block_ends_open_questions_and_reading_only_does_nothing_else() {
    let world = World::new().await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    prepare(&world, &phone, session, "movement.Submit")
        .await
        .unwrap();
    crate::blocking::block(&world).await;
    let open = "approval_state WHERE state = 'cancelled'";
    assert_eq!(count(&world, open), "1");
    let again = prepare(&world, &phone, session, "movement.Submit").await;
    assert!(again.is_err());

    crate::blocking::unblock(&world).await;
    world.write(
        "UPDATE identity.access SET state = 'read_only', read_until = now() + interval '1 day'",
    );
    let session = sign_in(&world, &phone).await;
    // Decisions taken here: no renewal while reading only; the person signs in again.
    let renewed = renew(&world, session, &phone.phone_key).await;
    assert_eq!(module_error(renewed), E::AccessBlocked);
    let asked = prepare(&world, &phone, session, "movement.Submit").await;
    assert_eq!(module_error(asked), E::AccessBlocked);
    let switched = switch(&world, &phone, session, IdentityRole::Merchant).await;
    assert_eq!(module_error(switched), E::AccessBlocked);
    // The database itself refuses a question while access is not open.
    let insert = "INSERT INTO identity.approval (id, reference, kind, subject, party_id, level,
         content_hash, expires_at) SELECT gen_random_uuid(), 'r', 'change', 's', party_id,
         'approve', sha256('c'), now() + interval '1 minute' FROM identity.access";
    assert!(try_write(&world, insert).contains("access is closed"));
}

/// The error of a statement that the role of the module may not do.
pub(crate) fn try_write(world: &World, statement: &str) -> String {
    let cause = "SELECT kit.open_cause('test', sha256('a'), 'identity.StartSignIn', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let role = "SET LOCAL ROLE identity_write";
    let done = world
        .db
        .psql("identity", &["BEGIN", cause, role, statement, "COMMIT"]);
    format!("{:?}", done.unwrap_err())
}

// Verifies: IDN-060.
// Verifies: IDN-061.
// Verifies: IDN-062.
#[tokio::test]
async fn a_person_acts_for_a_shop_only_while_the_right_holds() {
    let world = World::new().await;
    let phone = trusted(&world);
    let first = sign_in(&world, &phone).await;
    *world.answers.rights.lock().unwrap() = vec![false];
    let denied = switch(&world, &phone, first, IdentityRole::Merchant).await;
    assert_eq!(refused(denied), GeneralError::NotAllowed);
    // No answer of `party` is no right.
    assert!(
        switch(&world, &phone, first, IdentityRole::Merchant)
            .await
            .is_err()
    );
    assert_eq!(running(&world, ""), "1");

    *world.answers.rights.lock().unwrap() = vec![true, true];
    let shop = switch(&world, &phone, first, IdentityRole::Merchant)
        .await
        .unwrap();
    assert_eq!(shop.session.party_id, Some(PartyId::parse(PARTY).unwrap()));
    assert_eq!(shop.session.role, Some(IdentityRole::Merchant));
    assert_eq!(
        shop.session.acting_for,
        Some(EntityRef::parse(SHOP).unwrap())
    );
    let claims = world.answers.claims.lock().unwrap().clone().unwrap();
    assert_eq!(claims.role, IdentityRole::Merchant);
    assert_eq!(claims.session, shop.session.id);
    assert_eq!(running(&world, ""), "1");
    assert!(renew(&world, first, &phone.phone_key).await.is_err());

    // The right ends between the check and the new session.
    *world.answers.rights.lock().unwrap() = vec![true, false];
    let late = switch(&world, &phone, shop.session.id, IdentityRole::Merchant).await;
    assert_eq!(refused(late), GeneralError::NotAllowed);
    assert_eq!(running(&world, ""), "0");

    let again = sign_in(&world, &phone).await;
    *world.answers.rights.lock().unwrap() = vec![true, true];
    switch(&world, &phone, again, IdentityRole::Merchant)
        .await
        .unwrap();
    let whom = EntityRef::parse(SHOP).unwrap();
    let person = Some(PartyId::parse(PARTY).unwrap());
    let mut context = world.context();
    let ended = world.sign_in.right_ended(&mut context, person, &whom).await;
    assert_eq!(ended.unwrap(), 1);
    let ended = world.sign_in.right_ended(&mut context, None, &whom).await;
    assert_eq!(ended.unwrap(), 0);
    // Both ends for the lost right are noted: the late one above and this one.
    assert_eq!(count(&world, "ended WHERE reason = 'relation_ended'"), "2");

    // A role without a sign-in to switch from, and one sign-in counted twice.
    let forged = "INSERT INTO identity.session (id, party_id, device_id, key, channel, path,
        state, way, signed_in_at, sign_in_evidence, role, acting_for, switched_from, created_at,
        last_token_at, expires_at) SELECT gen_random_uuid(), party_id, device_id, key, channel,
        path, 'active', way, signed_in_at, sign_in_evidence, 'merchant',
        'mer_01jv000000e00800000000000b', id, now(), now(), expires_at FROM identity.session
        WHERE end_reason = 'relation_ended'";
    assert!(try_write(&world, forged).contains("no sign-in to switch from"));
}

fn approved<O: Declared>(
    session: SessionId,
    key: &PhoneKey,
    plus: bool,
    n: u8,
) -> Result<Admitted<O>, GeneralError> {
    let cell = kit_ids::CellId::parse(CELL).unwrap();
    let party = PartyId::parse(PARTY).unwrap();
    let thumb = PersonKey::new(&key.public()).unwrap().thumbprint();
    let thumb = Hash::parse(&hex(thumb.as_bytes())).unwrap();
    let token = Session::proven(session, party, thumb);
    let strength = if plus {
        Strength::ApprovePlus
    } else {
        Strength::Approve
    };
    let id = ApprovalId::parse("apr_01jv000000e00800000000000a").unwrap();
    let content = Hash::parse(&"a".repeat(64)).unwrap();
    let act = Code::parse("change:identity_phone:phone").unwrap();
    let approval = Approved::proven(id, strength, act, content);
    let channel = kit_contract::Channel::App;
    let principal = Principal::person(cell, channel, Caller::Customer, token, Some(approval));
    let now = kit_ids::Clock::now(&kit_ids::SystemClock).unix_millis();
    let until = Instant::from_unix_millis(now + 30_000).unwrap();
    let key = UuidText::parse(&format!("01890000-0000-7000-8000-0000000000{n:02}")).unwrap();
    let device = Device {
        id: kit_ids::DeviceId::parse(DEVICE).unwrap(),
        assurance: Assurance::Al2,
    };
    let principal = principal.unwrap().on_device(device);
    Admitted::check(&Call::new(principal, until).with_key(key))
}

const NUMBER: &str = "+251911000001";

/// The keyed hash of the module, with the key that the test gave it.
fn keyed(label: &str, parts: &[&[u8]]) -> String {
    let key = hmac::Key::new(hmac::HMAC_SHA256, &[1; 32]);
    let mut context = hmac::Context::with_key(&key);
    for part in core::iter::once(&label.as_bytes()).chain(parts) {
        context.update(&u64::try_from(part.len()).unwrap().to_be_bytes());
        context.update(part);
    }
    hex(context.sign().as_ref())
}

/// The code that the SMS to the new number would have carried, written as the module keeps it.
pub(crate) fn code_for_new_number(world: &World, session: SessionId, code: &str) {
    let number = keyed("number", &[NUMBER.as_bytes()]);
    let hash = keyed("code", &[&session.to_bytes(), code.as_bytes()]);
    let id = hex(&session.to_bytes());
    world.write(&format!(
        "UPDATE identity.sms_code SET voided_at = now() WHERE session_id = '{id}'
             AND purpose = 'phone_change' AND voided_at IS NULL AND used_at IS NULL;
         INSERT INTO identity.sms_code (session_id, purpose, number_hash, code_hash,
             max_tries, made_at, expires_at)
         VALUES ('{id}', 'phone_change', '\\x{number}', '\\x{hash}', 3, now(),
             now() + interval '5 minutes')"
    ));
}

pub(crate) async fn renumber(
    world: &World,
    phone: &Phone,
    session: SessionId,
    (code, plus, key): (&str, bool, u8),
) -> Result<(), Halt<E>> {
    let admitted = approved::<op::ChangePhone>(session, &phone.phone_key, plus, key).unwrap();
    let request = ChangePhoneRequest {
        new_phone: PersonalText::new(NUMBER.to_owned()),
        sms_code: Token::parse(code).unwrap(),
    };
    let mut context = world.context();
    let sign_in = &world.sign_in;
    let done = sign_in.change_phone(&mut context, &admitted, request).await;
    done.map(|_| ())
}

// Verifies: IDN-076.
#[tokio::test]
async fn a_number_changes_with_a_code_and_not_more_often_than_allowed() {
    let world = World::new().await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    let code = "314159";
    code_for_new_number(&world, session, code);
    // One proof is not enough: the request is not even admitted.
    let low = approved::<op::ChangePhone>(session, &phone.phone_key, false, 1);
    assert_eq!(low.err(), Some(GeneralError::ApprovalRequired));
    let guessed = renumber(&world, &phone, session, ("271828", true, 1)).await;
    assert_eq!(module_error(guessed), E::SmsCodeWrong);
    assert_eq!(count(&world, "phone_change"), "0");

    renumber(&world, &phone, session, (code, true, 1))
        .await
        .unwrap();
    // The same request again reaches `party` again and counts once.
    renumber(&world, &phone, session, (code, true, 1))
        .await
        .unwrap();
    assert_eq!(count(&world, "phone_change"), "1");
    assert_eq!(world.answers.numbers.lock().unwrap().len(), 2);
    code_for_new_number(&world, session, code);
    let more = renumber(&world, &phone, session, (code, true, 2)).await;
    assert_eq!(module_error(more), E::PhoneChangeLimit);
    assert_eq!(world.answers.numbers.lock().unwrap().len(), 2);

    // A SIM that changed lately is not accepted.
    *world.answers.sim.lock().unwrap() = Some(identity::Sim {
        changed_at: Some(world.now()),
    });
    let swapped = renumber(&world, &phone, session, (code, true, 3)).await;
    assert_eq!(module_error(swapped), E::SmsCodeNotAccepted);
}

// Verifies: IDN-075.
// Example: IDN-075/a.
#[tokio::test]
async fn during_the_cooling_off_nothing_is_raised_and_the_new_phone_is_no_other_phone() {
    let world = World::new().await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    let other = "0199f000-0000-7000-8000-0000000000aa";
    world.write(&format!(
        "UPDATE identity.access SET security_event = 'new_device',
         security_event_at = now() - interval '1 second',
         cooling_off_until = now() + interval '21 hours';
         INSERT INTO identity.device (id, party_id) SELECT '{other}', party_id
         FROM identity.access"
    ));
    let raise = prepare(&world, &phone, session, "pricing.SetOwnLimit").await;
    let E::CoolingOff { after } = module_error(raise) else {
        panic!("not the cooling-off");
    };
    assert!(after.as_secs() > 20 * 3600);
    code_for_new_number(&world, session, "123456");
    let change = renumber(&world, &phone, session, ("123456", true, 3)).await;
    assert!(matches!(module_error(change), E::CoolingOff { .. }));
    let by_hand = "INSERT INTO identity.phone_change (action_key, party_id, number_hash)
        SELECT gen_random_uuid(), party_id, sha256('n') FROM identity.access";
    assert!(try_write(&world, by_hand).contains("cannot change now"));

    // The phone that was just trusted is not asked for the second proof.
    let fresh =
        format!("SELECT identity.fresh_phone(id) FROM identity.device WHERE id <> '{other}'");
    assert_eq!(world.db.ask(&fresh), "t");
    let prepared = prepare(&world, &phone, session, "movement.Reverse")
        .await
        .unwrap();
    let admitted = asked::<op::RequestSecondProof>(session, PARTY, &phone.phone_key);
    let request = RequestSecondProofRequest {
        approval_id: prepared.approval_id,
        asked: IdentityAsked::DeviceId(kit_ids::DeviceId::parse(DEVICE).unwrap()),
    };
    let mut context = world.context();
    let sign_in = &world.sign_in;
    let asked = sign_in
        .request_second_proof(&mut context, &admitted, request)
        .await;
    assert!(asked.is_err());
}

pub(crate) fn sealed(key: &PhoneKey, what: &str) -> IdentitySealedPin {
    let shown = shown();
    let signed = SignedBytes::new(&cell(), what.as_bytes(), shown.as_bytes());
    IdentitySealedPin {
        envelope: b64(ENVELOPE),
        content: b64(what.as_bytes()),
        shown: b64(shown.as_bytes()),
        signature: Some(b64(&key.sign(signed.as_bytes()))),
        ussd_input: None,
        to_name: None,
    }
}

/// The answer of the PIN service to the change with these three entries.
pub(crate) fn pin_script(phone: &Phone) -> String {
    let envelope = |what: &str| {
        let sealed = sealed(&phone.phone_key, what);
        format!(
            r#"{{"envelope": "{}", "content": "{}", "shown": "{}"}}"#,
            sealed.envelope.as_str(),
            sealed.content.as_str(),
            sealed.shown.as_str()
        )
    };
    let maker = format!(
        r#"{{"phone": {{"deviceId": "{DEVICE}", "phoneKey": "{}"}}}}"#,
        phone.phone_key.thumbprint()
    );
    format!(
        r#"[{{"name": "changed", "operation": "SetPin", "caller": "system",
        "request": {{"partyId": "{PARTY}", "entries": {{"first": {}, "second": {},
        "present": {}, "firstMaker": {maker}, "secondMaker": {maker},
        "presentMaker": {maker}}}}},
        "answer": {{"pinSetAt": "2026-12-01T09:15:04.120Z", "pinWay": "PIN_WAY_CHANGED"}},
        "varies": ["pinSetAt"]}}]"#,
        envelope("new"),
        envelope("again"),
        envelope("present"),
    )
}

pub(crate) async fn change_pin(
    world: &World,
    phone: &Phone,
    session: SessionId,
    present: IdentitySealedPin,
) -> Result<(), Halt<E>> {
    let admitted = asked::<op::ChangePin>(session, PARTY, &phone.phone_key);
    let request = ChangePinRequest {
        entries: IdentityPinEntries {
            first: sealed(&phone.phone_key, "new"),
            second: sealed(&phone.phone_key, "again"),
        },
        present,
    };
    let mut context = world.context();
    let done = world
        .sign_in
        .change_pin(&mut context, &admitted, request)
        .await;
    done.map(|_| ())
}

// Verifies: IDN-009.
#[tokio::test]
async fn a_new_pin_needs_three_signed_entries_and_ends_every_other_session() {
    let empty = World::new().await;
    let phone = trusted(&empty);
    let script = pin_script(&phone);
    let keys = proofs::Keys::new(Vec::new()).unwrap();
    let world = empty.again(PinFake::new(&script).unwrap(), keys);
    let other = sign_in(&world, &phone).await;
    let session = sign_in(&world, &phone).await;
    let forged = sealed(&PhoneKey::new(), "present");
    let wrong = change_pin(&world, &phone, session, forged).await;
    assert_eq!(module_error(wrong), E::ProofInvalid);
    assert_eq!(running(&world, ""), "2");

    let present = sealed(&phone.phone_key, "present");
    change_pin(&world, &phone, session, present).await.unwrap();
    assert_eq!(running(&world, ""), "1");
    assert!(renew(&world, other, &phone.phone_key).await.is_err());
    renew(&world, session, &phone.phone_key).await.unwrap();
    let noted = "signal WHERE kind = 'pin_changed'";
    assert_eq!(count(&world, noted), "1");
}

async fn new_number_code(world: &World, phone: &Phone, session: SessionId) -> Result<(), E> {
    let admitted = asked::<op::SendCode>(session, PARTY, &phone.phone_key);
    let request = SendCodeRequest {
        purpose: IdentityCodePurpose::PhoneChange,
        session_id: None,
        new_phone: Some(PersonalText::new(NUMBER.to_owned())),
    };
    let mut context = world.context();
    let sign_in = &world.sign_in;
    match sign_in.send_code(&mut context, &admitted, request).await {
        Ok(_) => Ok(()),
        Err(halt) => Err(module_error(Err::<(), _>(halt))),
    }
}

// Verifies: IDN-076, IDN-023, IDN-120.
#[tokio::test(flavor = "multi_thread")]
async fn the_person_signed_in_proves_a_new_number_with_a_code_sent_to_it() {
    let world = World::new().await;
    let phone = trusted(&world);
    let session = sign_in(&world, &phone).await;
    // A code of another purpose proves nothing about the new number.
    let before = world.answers.codes.lock().unwrap().len();
    world.write(&format!(
        "INSERT INTO identity.sms_code (session_id, purpose, number_hash, code_hash,
             max_tries, made_at, expires_at)
         VALUES ('{}', 'sign_in', '\\x{}', '\\x{}', 3, now(), now() + interval '5 minutes')",
        hex(&session.to_bytes()),
        keyed("number", &[NUMBER.as_bytes()]),
        keyed("code", &[&session.to_bytes(), b"161803"]),
    ));
    let other = renumber(&world, &phone, session, ("161803", true, 1)).await;
    assert_eq!(module_error(other), E::SmsCodeWrong);

    // A SIM that changed yesterday gets no code.
    *world.answers.sim.lock().unwrap() = Some(identity::Sim {
        changed_at: Some(world.now()),
    });
    let swapped = new_number_code(&world, &phone, session).await;
    assert_eq!(swapped, Err(E::SmsCodeNotAccepted));
    assert_eq!(world.answers.codes.lock().unwrap().len(), before);
    *world.answers.sim.lock().unwrap() = Some(identity::Sim { changed_at: None });

    new_number_code(&world, &phone, session).await.unwrap();
    let code = world.answers.codes.lock().unwrap().last().cloned().unwrap();
    renumber(&world, &phone, session, (&code, true, 2))
        .await
        .unwrap();
    assert_eq!(count(&world, "phone_change"), "1");
}
