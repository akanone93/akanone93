// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The situations of sign-ins and sessions for the checks of the interface.

use std::sync::Arc;

use crate::bank::FakeBank;
use identity::Settings;

use crate::external;
use identity::{
    IdentityCodePurpose, IdentityPinState, IdentityRecoveryCase, IdentitySignInStart,
    RegisterDeviceRequest, SendCodeRequest, ServiceLevel, Sim, StartRecoveryRequest, StopState, op,
};
use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Declared, PersonalText, UuidText, Value, Wire};
use kit_ids::SessionId;

use crate::newphone::{NUMBER, add_proof, joining, sealed, start_by_number, with_pin};
use crate::passkeys::{base64 as standard, number};
use crate::phone::{base64, content, row_id, unbase64};
use crate::stage::{
    OLD_PHONE, PASS, PHONE, SESSION, Staged, add_phone, add_session, behind, caller, encoded,
    end_session, pin_case, real_evidence, real_sealed, sample_evidence, sample_id, sample_sealed,
    settle, soon, text, with_pins,
};
use crate::stage_means;
use crate::world::{DEVICE, PARTY, PhoneKey, World, public, shown};
use identity::{IdentityFaceCheck, IdentityProof};

/// The situations of a sign-in that has begun.
pub(crate) async fn sign_in(mut staged: Staged, given: &str, operation: &str) -> Staged {
    let (operation, recovering) = match operation.split_once('+') {
        Some((operation, _)) => (operation, true),
        None => (operation, false),
    };
    if operation == "SetPin" {
        return first_pin(staged, given).await;
    }
    if recovering {
        if given == "nobody has this number" {
            staged.world.answers.person.lock().unwrap().clear();
        }
        let (session, _) = start_by_number(&staged.world, NUMBER).await;
        name(&mut staged, &sample_id("ses", 2), &session.to_string());
        register(&mut staged, session).await;
        recovery_of(&staged.world, session).await;
        return staged;
    }
    if given == "the person of the bank's own sign-in is not linked" {
        return unlinked(staged).await;
    }
    match given {
        "nobody has this number" => staged.world.answers.person.lock().unwrap().clear(),
        "a sign-in on a new phone waits for its proofs"
        | "the old phone has denied the question"
        | "the old phone has not answered in time"
        | "the SIM changed two days ago"
        | "the largest number of codes was sent"
        | "two persons use the phone"
        | "the service level is safe" => return waiting(staged, given, operation).await,
        "a sign-in on a trusted phone has begun"
        | "the risk check refuses"
        | "the fingers of the phone have changed"
        | "the phone is blocked" => return known_phone(staged, given).await,
        "the access is blocked" if operation == "CompleteSignIn" => {
            return known_phone(staged, given).await;
        }
        "the old phone has allowed the new one"
        | "the person has the largest number of phones"
        | "the new phone belongs to a child with a guardian" => return joined(staged, given).await,
        "a browser has begun a sign-in" | "the app has scanned the code of the browser" => {
            return browser(staged, given).await;
        }
        _ => {}
    }
    if operation == "StartSignIn" {
        let key = encoded(&PhoneKey::new().public());
        staged.swaps.push((text("YmsgMQ=="), key));
    }
    staged
}

/// A sign-in at the bank that knows nobody here: its right answer for a subject without a link.
async fn unlinked(mut staged: Staged) -> Staged {
    let bank = Arc::new(FakeBank::new());
    *staged.world.answers.bank.lock().unwrap() = Some(bank.clone());
    staged.world = staged.world.settle(Settings::default());
    let begun = external::begin(&staged.world).await;
    let claims = external::claims(&staged.world, &begun.nonce, ("", ""));
    let token = bank.sign(external::HEADER, &claims);
    bank.signed_in("code-1", &external::challenge(), token);
    name(
        &mut staged,
        &sample_id("ses", 2),
        &begun.session.to_string(),
    );
    staged.swaps.push((text("state-1"), text(&begun.state)));
    staged
        .swaps
        .push((text("verifier-1"), text(external::VERIFIER)));
    staged
}

/// A sign-in by number with its phone, the code and the face check, of a person without a PIN
/// and without a phone, and the PIN service that knows its two entries.
async fn first_pin(mut staged: Staged, given: &str) -> Staged {
    let person = "pty_01jv000000e00800000000000b";
    person.clone_into(&mut staged.world.answers.person.lock().unwrap());
    *staged.world.answers.pin_says.lock().unwrap() = Some(IdentityPinState::NotSet);
    let (session, until) = start_by_number(&staged.world, NUMBER).await;
    name(&mut staged, &sample_id("ses", 2), &session.to_string());
    let (phone, registered) = register(&mut staged, session).await;
    let code = send(&staged.world, session).await.unwrap();
    let code = IdentityProof::SmsCode(kit_contract::Token::parse(&code).unwrap());
    add_proof(&staged.world, session, code).await.unwrap();
    face_of(&staged.world, session).await;

    let binding = proofs::Binding {
        reference: proofs::Word::read(&session.to_string()).unwrap(),
        until: proofs::Instant::from_millis(u64::try_from(until.unix_millis()).unwrap()).unwrap(),
    };
    let first = proofs::Hash::of(b"pin_new");
    let entries = [
        ("pin_new", "pin_new", proofs::Entry::PinNew),
        ("phone_add", "pin_again", proofs::Entry::PinAgain(first)),
    ];
    let mut envelopes = Vec::new();
    for (sample, label, entry) in entries {
        let content = proofs::content(&entry, &binding, proofs::Channel::App);
        let content = content.unwrap().write().unwrap();
        let real = real_sealed(&phone, label, content.as_bytes());
        staged.swaps.push((sample_sealed(sample), real));
        envelopes.push(format!(
            r#"{{"envelope": "{}", "content": "{}", "shown": "{}"}}"#,
            base64(label.as_bytes()),
            base64(content.as_bytes()),
            base64(shown().as_bytes()),
        ));
    }
    let maker = format!(
        r#"{{"phone": {{"deviceId": "{}", "phoneKey": "{}"}}}}"#,
        registered.device_id,
        phone.thumbprint()
    );
    let request = format!(
        r#"{{"partyId": "{person}", "phone": "{NUMBER}", "entries": {{"first": {},
        "second": {}, "firstMaker": {maker}, "secondMaker": {maker}}}}}"#,
        envelopes[0], envelopes[1]
    );
    let end = if given == "the chosen PIN is one repeated digit" {
        r#""refusal": {"code": "WLT-1354"}"#
    } else {
        r#""answer": {"pinSetAt": "2026-12-01T09:15:04.120Z", "pinWay": "PIN_WAY_FIRST"}"#
    };
    staged.world = with_pins(staged.world, &[pin_case("SetPin", &request, end)]);
    staged
}

/// The sample of this ID names what the preparation has made.
pub(crate) fn name(staged: &mut Staged, sample: &str, real: &str) {
    let sample = text(sample);
    staged.swaps.retain(|(from, _)| *from != sample);
    staged.swaps.push((sample, text(real)));
}

pub(crate) async fn register(
    staged: &mut Staged,
    session: SessionId,
) -> (PhoneKey, identity::RegisterDeviceResponse) {
    let (phone, approval) = (PhoneKey::new(), PhoneKey::new());
    let label = |value: &str| PersonalText::new(value.to_owned());
    let request = RegisterDeviceRequest {
        session_id: session,
        phone_key: standard(&phone.public()),
        phone_key_proof: standard(b"hardware"),
        approval_key: Some(standard(&approval.public())),
        name: label("New phone"),
        model: label("Model B"),
        system: label("System 15"),
        first_entry_hash: None,
    };
    let admitted = public::<op::RegisterDevice>();
    let mut context = staged.world.context();
    let sign_in = &staged.world.sign_in;
    let answer = sign_in
        .register_device(&mut context, &admitted, request)
        .await;
    (phone, answer.unwrap())
}

pub(crate) async fn face_of(world: &World, session: SessionId) {
    let check = IdentityProof::Face(IdentityFaceCheck {
        check_ref: kit_contract::Token::parse("check-1").unwrap(),
    });
    add_proof(world, session, check).await.unwrap();
}

async fn recovery_of(world: &World, session: SessionId) {
    let request = StartRecoveryRequest {
        case: IdentityRecoveryCase::LostPhone,
        session_id: Some(session),
        party_id: None,
        new_phone: None,
    };
    let admitted = public::<op::StartRecovery>();
    let mut context = world.context();
    let sign_in = &world.sign_in;
    let begun = sign_in.start_recovery(&mut context, &admitted, request);
    begun.await.unwrap();
}

async fn send(world: &World, session: SessionId) -> Result<String, ()> {
    let request = SendCodeRequest {
        purpose: IdentityCodePurpose::SignIn,
        session_id: Some(session),
        new_phone: None,
    };
    // A key of its own: the checks of the interface use the usual one for their request.
    let ask = Ask::new(op::SendCode::OPERATION, Caller::Public).unwrap();
    let key = UuidText::parse("01890000-0000-7000-8000-0000000000fe").unwrap();
    let admitted: Admitted<op::SendCode> =
        Admitted::check(&ask.call().unwrap().with_key(key)).unwrap();
    let mut context = world.context();
    let sent = world
        .sign_in
        .send_code(&mut context, &admitted, request)
        .await;
    sent.map_err(drop)?;
    Ok(world.answers.codes.lock().unwrap().last().unwrap().clone())
}

/// A sign-in by number that waits, and what the situation adds to it.
async fn waiting(mut staged: Staged, given: &str, operation: &str) -> Staged {
    let (session, _) = start_by_number(&staged.world, NUMBER).await;
    name(&mut staged, &sample_id("ses", 2), &session.to_string());
    if operation == "RegisterDevice" {
        for (sample, key) in [("cGsgMg==", PhoneKey::new()), ("YWsgMg==", PhoneKey::new())] {
            staged.swaps.push((text(sample), encoded(&key.public())));
        }
        crowd(&staged, given);
        return staged;
    }
    let registers = operation == "CompleteSignIn" || operation == "StartRecovery";
    if registers {
        let (phone, registered) = register(&mut staged, session).await;
        let content = unbase64(registered.content.as_str());
        let real = real_sealed(&phone, "phone_add", &content);
        staged.swaps.push((sample_sealed("phone_add"), real));
        name(
            &mut staged,
            &sample_id("dev", 2),
            &registered.device_id.to_string(),
        );
    }
    match given {
        "the SIM changed two days ago" => {
            let changed_at = Some(soon(&staged.world, -2 * 86_400));
            *staged.world.answers.sim.lock().unwrap() = Some(Sim { changed_at });
        }
        "the largest number of codes was sent" => {
            for _ in 0..40 {
                let sent = send(&staged.world, session);
                if sent.await.is_err() {
                    break;
                }
            }
        }
        _ if operation == "AddProof" => {
            let code = send(&staged.world, session).await.unwrap();
            staged.swaps.push((text("482913"), text(&code)));
        }
        _ => {}
    }
    staged
}

/// Who else uses the phone, and the level of the service.
fn crowd(staged: &Staged, given: &str) {
    if given == "the service level is safe" {
        let safe = StopState {
            stopped: identity::Stopped::No,
            level: ServiceLevel::Safe,
        };
        *staged.world.answers.stops.lock().unwrap() = Some(safe);
    }
    if given == "two persons use the phone" {
        *staged.world.answers.platform.lock().unwrap() = Some("one-phone".to_owned());
        for n in ["b", "c"] {
            let (party, device) = (
                row_id(&format!("pty_01jv000000e00800000000000{n}")),
                row_id(&format!("dev_01jv000000e00800000000000{n}")),
            );
            staged.world.write(&format!(
                "INSERT INTO identity.access (party_id) VALUES ('{party}');
                 INSERT INTO identity.device (id, party_id, platform_device_id)
                 VALUES ('{device}', '{party}', 'one-phone')"
            ));
        }
    }
}

/// A sign-in of the trusted phone that waits for its confirmation.
async fn known_phone(mut staged: Staged, given: &str) -> Staged {
    let device = kit_ids::DeviceId::parse(PHONE).unwrap();
    let begun = staged
        .world
        .start(IdentitySignInStart::DeviceId(device))
        .await;
    let session = begun.session_id;
    name(&mut staged, &sample_id("ses", 1), &session.to_string());
    let content = content(session, begun.expires_at);
    let real = real_evidence(&staged.approval_key, content.as_bytes());
    staged
        .swaps
        .push((sample_evidence("sign_in"), real.clone()));
    staged
        .swaps
        .push((sample_evidence("sign_in with an ended key"), real));
    let phone = row_id(PHONE);
    match given {
        "the risk check refuses" => *staged.world.answers.risk.lock().unwrap() = Some("refuse"),
        "the fingers of the phone have changed" => staged.world.write(&format!(
            "UPDATE identity.device_key SET ended_at = now(), end_reason = 'replaced'
             WHERE device_id = '{phone}' AND kind = 'approval'"
        )),
        "the phone is blocked" => staged.world.write(&format!(
            "UPDATE identity.device SET state = 'blocked' WHERE id = '{phone}'"
        )),
        "the access is blocked" => staged
            .world
            .write("UPDATE identity.access SET state = 'blocked', blocked_by = 'staff'"),
        _ => {}
    }
    staged
}

/// A new phone with all its proofs, whose PIN the PIN service knows.
async fn joined(mut staged: Staged, given: &str) -> Staged {
    if given == "the person has the largest number of phones" {
        let keys = (PhoneKey::new(), PhoneKey::new());
        let pass = keys.0.thumbprint();
        add_phone(
            &staged.world,
            OLD_PHONE,
            "Old phone",
            (&pass, &keys.0, &keys.1),
        );
        let settings = identity::Settings {
            max_devices: 2,
            ..identity::Settings::default()
        };
        staged = settle(staged, settings);
    }
    let joining = joining(&staged.world).await;
    if given == "the new phone belongs to a child with a guardian" {
        let party = row_id(PARTY);
        staged.world.write(&format!(
            "INSERT INTO identity.guardian (party_id, guardian_id)
             VALUES ('{party}', uuidv7())"
        ));
    }
    name(
        &mut staged,
        &sample_id("ses", 2),
        &joining.session.to_string(),
    );
    let device = joining.registered.device_id.to_string();
    name(&mut staged, &sample_id("dev", 2), &device);
    let inner = |value: &Value| value.get("sealedPin").cloned().unwrap();
    let real = inner(&sealed(&joining).write());
    staged.swaps.push((sample_sealed("phone_add"), real));
    let other = PhoneKey::new();
    let content = unbase64(joining.registered.content.as_str());
    let real = real_sealed(&other, "phone_add", &content);
    staged
        .swaps
        .push((sample_sealed("phone_add of other keys"), real));
    staged.world = with_pin(staged.world, &joining);
    staged
}

/// A browser that shows its code.
async fn browser(mut staged: Staged, given: &str) -> Staged {
    let key = PhoneKey::new();
    let start = IdentitySignInStart::Browser(identity::IdentityBrowserStart {
        public_key: standard(&key.public()),
    });
    let begun = staged.world.start(start).await;
    name(
        &mut staged,
        &sample_id("ses", 3),
        &begun.session_id.to_string(),
    );
    let code = begun.web_code.unwrap().as_str().to_owned();
    staged
        .swaps
        .push((text("01jv0000000000000000000web"), text(&code)));
    staged.swaps.push((text("Browser 1"), text("A browser")));
    staged.swaps.push((text("Town, XX"), text("A town")));
    if given == "the app has scanned the code of the browser" {
        let request = identity::ScanWebCodeRequest {
            code: kit_contract::Token::parse(&code).unwrap(),
        };
        let mut context = staged.world.context();
        let admitted = caller::<op::ScanWebCode>();
        let sign_in = &staged.world.sign_in;
        let scanned = sign_in
            .scan_web_code(&mut context, &admitted, request)
            .await;
        scanned.unwrap();
    }
    staged
}

/// The situations of sessions, phones and the PIN of the caller.
pub(crate) async fn sessions(mut staged: Staged, given: &str, operation: &str) -> Staged {
    match given {
        "the session was ended by staff" => end_session(&staged.world, "staff"),
        "the session is locked"
        | "three wrong PINs were entered"
        | "the PIN is locked"
        | "the PIN service does not answer" => return locked(staged, given),
        "the person has never set a PIN" => {
            *staged.world.answers.pin_says.lock().unwrap() = Some(IdentityPinState::NotSet);
        }
        "a phone was removed" => removed(&mut staged),
        "a user of the company is signed in at a browser" => company(&staged),
        "the person has two sessions" => {
            add_session(
                &staged.world,
                &row_id(&sample_id("ses", 2)),
                Some(&row_id(PHONE)),
                PASS,
            );
        }
        _ => {}
    }
    match operation {
        "WatchEnded" if given.is_empty() => position(&mut staged).await,
        "ListSecurityEvents" => history(&staged),
        "ListDevices" => {
            cooling(&staged);
            stage_means::passkey(&mut staged).await;
        }
        "RemovePasskey" => stage_means::passkey(&mut staged).await,
        "AddPasskey" => stage_means::new_passkey(&mut staged).await,
        "RemoveDevice" => return stage_means::old_and_removable(staged),
        "ChangePin" => return stage_means::pin_change(staged, given),
        "GetSecurityState" if !given.is_empty() => cooling(&staged),
        _ => {}
    }
    staged
}

fn cooling(staged: &Staged) {
    staged.world.write(
        "UPDATE identity.access SET cooling_off_until = now() + interval '1 day',
             security_event = 'new_device', security_event_at = now(), sim_checked_at = now()",
    );
}

/// A locked screen, and what the PIN service says to the entry of the unlock.
fn locked(mut staged: Staged, given: &str) -> Staged {
    let session = row_id(SESSION);
    staged.world.write(&format!(
        "UPDATE identity.session SET state = 'locked', locked_at = now() WHERE id = '{session}'"
    ));
    let id = SessionId::parse(SESSION).unwrap();
    let until = soon(&staged.world, 240);
    let signed = content(id, until);
    let finger = real_evidence(&staged.approval_key, signed.as_bytes());
    staged.swaps.push((sample_evidence("sign_in"), finger));
    let mut cases = Vec::new();
    for (label, code, values) in [
        ("sign_in", refusal_of(given), values_of(given)),
        ("sign_in of another session", "WLT-1356", ""),
    ] {
        let real = real_sealed(&staged.phone_key, label, signed.as_bytes());
        staged.swaps.push((sample_sealed(label), real));
        let request = format!(
            r#"{{"partyId": "{PARTY}", "purpose": "PIN_PURPOSE_SIGN_IN",
            "maker": {{"phone": {{"deviceId": "{PHONE}", "phoneKey": "{PASS}"}}}},
            "envelope": {{"envelope": "{}", "content": "{}", "shown": "{}"}}}}"#,
            base64(label.as_bytes()),
            base64(signed.as_bytes()),
            base64(shown().as_bytes()),
        );
        let end = format!(r#""refusal": {{"code": "{code}"{values}}}"#);
        cases.push(pin_case("CheckPin", &request, &end));
    }
    let stranger = real_evidence(&PhoneKey::new(), signed.as_bytes());
    let elsewhere = String::from_utf8(unbase64(stranger.as_str().unwrap())).unwrap();
    let elsewhere = elsewhere.replace(PHONE, DEVICE);
    let sample = sample_evidence("sign_in of another phone");
    staged.swaps.push((sample, encoded(elsewhere.as_bytes())));
    staged.world = with_pins(staged.world, &cases);
    staged
}

fn refusal_of(given: &str) -> &'static str {
    match given {
        "three wrong PINs were entered" => "WLT-1352",
        "the PIN is locked" => "WLT-1353",
        _ => "WLT-1359",
    }
}

fn values_of(given: &str) -> &'static str {
    match given {
        "three wrong PINs were entered" => r#", "values": {"after": "60 s"}"#,
        "the PIN service does not answer" => r#", "values": {"after": "30 s"}"#,
        _ => "",
    }
}

/// A second phone with one session, which has been removed.
fn removed(staged: &mut Staged) {
    let key = PhoneKey::new();
    let (session, device) = (row_id(&sample_id("ses", 2)), row_id(&sample_id("dev", 2)));
    let (party, public, thumb) = (
        row_id(PARTY),
        crate::world::hex(&key.public()),
        key.thumbprint(),
    );
    staged.world.write(&format!(
        "INSERT INTO identity.device (id, party_id) VALUES ('{device}', '{party}');
         INSERT INTO identity.device_key (thumbprint, public_key, kind, device_id, party_id,
             hardware_proof, enrolment) VALUES ('{thumb}', decode('{public}', 'hex'), 'phone',
             '{device}', '{party}', 'proof', 'enrolment');
         UPDATE identity.device SET state = 'trusted', trusted_at = now(),
             trust_basis = '{{branch,pin}}' WHERE id = '{device}'"
    ));
    add_session(&staged.world, &session, Some(&device), &thumb);
    staged.world.write(&format!(
        "UPDATE identity.device SET state = 'removed', removed_reason = 'person',
             removed_at = now() WHERE id = '{device}'"
    ));
    staged
        .swaps
        .push((text("thumbprint-of-phone-key-2"), text(&thumb)));
}

/// The position of the list of ends, as the watcher holds it.
async fn position(staged: &mut Staged) {
    let request = identity::WatchEndedRequest {
        after: None,
        lists_from: None,
    };
    let admitted = crate::stage::admitted_module::<op::WatchEnded>();
    let mut context = staged.world.context();
    let sign_in = &staged.world.sign_in;
    let watched = sign_in.watch_ended(&mut context, &admitted, request).await;
    let position = watched.unwrap().position;
    staged.swaps.push((text("2"), text(position.as_str())));
}

/// The history of the samples: a failed sign-in and, after it, a good one.
fn history(staged: &Staged) {
    behind(&staged.world, "signal", "DELETE FROM identity.signal");
    let party = row_id(PARTY);
    for (kind, device, session, code) in [
        (
            "sign_in_failed",
            row_id(&sample_id("dev", 2)),
            row_id(&sample_id("ses", 2)),
            "'WLT-1358'",
        ),
        ("signed_in", row_id(PHONE), row_id(SESSION), "NULL"),
    ] {
        staged.world.write(&format!(
            "INSERT INTO identity.signal (kind, party_id, device_id, session_id, code)
             VALUES ('{kind}', '{party}', '{device}', '{session}', {code})"
        ));
    }
}

/// A browser of a user of the company, in the role of the company: a sign-in at a browser
/// that was switched once. Both rows are written behind the guard of browser sessions.
fn company(staged: &Staged) {
    let (first, web) = (row_id(&sample_id("ses", 4)), row_id(&sample_id("ses", 3)));
    let party = row_id(PARTY);
    let fixed = format!(
        "key = '{PASS}', way = 'code', signed_in_at = '2026-01-01Z', sign_in_evidence = 'web'"
    );
    staged.world.write(&format!(
        "INSERT INTO identity.session (id, party_id, channel, path, state, expires_at)
         VALUES ('{first}', '{party}', 'business', 'web', 'starting',
             now() + interval '23 hours')"
    ));
    behind(
        &staged.world,
        "session",
        &format!(
            "UPDATE identity.session SET state = 'ended', end_reason = 'role_switched',
                 ended_at = now(), {fixed} WHERE id = '{first}'"
        ),
    );
    staged.world.write(&format!(
        "INSERT INTO identity.session (id, party_id, channel, path, state, switched_from,
             role, acting_for, key, way, signed_in_at, sign_in_evidence, expires_at)
         VALUES ('{web}', '{party}', 'business', 'web', 'starting', '{first}', 'business',
             'biz_01m8qedc00e008000000000001', '{PASS}', 'code', '2026-01-01Z', 'web',
             now() + interval '22 hours')"
    ));
    behind(
        &staged.world,
        "session",
        &format!(
            "UPDATE identity.session SET state = 'active', last_token_at = now()
             WHERE id = '{web}'"
        ),
    );
}

pub(crate) async fn answer_number(staged: &Staged) -> String {
    number(&staged.world, SessionId::parse(SESSION).unwrap())
        .await
        .unwrap()
}
