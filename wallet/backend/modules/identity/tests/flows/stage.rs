// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The situations of the samples of the interface on a real database: one person with a
//! trusted phone and an open session, which are the caller of the checks, and on top of it
//! what a situation names. A row is written by a statement where only time or another part
//! would bring it, and by the module itself where the row holds something sealed.

use identity::Settings;
use kit_contract::testing::admitted;
use kit_contract::{ActingFor, Approved, EntityRef};
use kit_contract::{Admitted, Call, Caller, Declared, Hash, Principal, Session, Value};
use kit_ids::{Instant, PartyId, SessionId};
use pin_fake::PinFake;
use proofs::{Algorithm, Draft, PinProof, PinPurpose};
use proofs::{PhoneSignature, SignedBytes, Word};

use crate::phone::{base64, row_id};
use crate::pin::pin_service;
use crate::ussd::common;
use crate::world::{DEVICE, PARTY, PhoneKey, World, cell, hex, shown};
use crate::{stage_approvals, stage_persons, stage_signin};

/// The session, the phone and the approval of the caller that the checks build.
pub(crate) const SESSION: &str = "ses_01jv000000e00800000000000e";
pub(crate) const PHONE: &str = "dev_01jv000000e00800000000000d";
pub(crate) const APPROVAL: &str = "apr_01jv000000e00800000000000f";
/// The thumbprint that the pass of the caller names.
pub(crate) const PASS: &str = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
const OUTLET: &str = "agt_01m8qedc00e008000000000001";
/// Another phone of the person.
pub(crate) const OLD_PHONE: &str = "dev_01m8qedc00e008000000000003";

pub(crate) struct Staged {
    pub(crate) world: World,
    pub(crate) phone_key: PhoneKey,
    pub(crate) approval_key: PhoneKey,
    /// What the samples say and what this database has, both ways.
    pub(crate) swaps: Vec<(Value, Value)>,
    pub(crate) changes: i64,
    /// The hash of a content that the person has confirmed for this situation.
    confirmed: Option<String>,
}

/// How many rows the database has counted as added, changed or removed. The keys of requests
/// are no effect of an operation.
pub(crate) fn changes(world: &World) -> i64 {
    let count = world.db.ask(
        "SELECT coalesce(sum(added + changed + removed), 0) FROM kit.changes
         WHERE relation <> 'identity.request'",
    );
    count.trim().parse().unwrap()
}

pub(crate) fn has_keys(world: &World) -> bool {
    let found = world
        .db
        .ask("SELECT EXISTS (SELECT 1 FROM identity.request)");
    found.trim() == "t"
}

/// A caller of the checks, as a request of the module at the preparation.
pub(crate) fn caller<O: Declared>() -> Admitted<O> {
    admitted::<O>(Caller::Customer).unwrap()
}

pub(crate) fn text(value: &str) -> Value {
    Value::String(value.to_owned())
}

pub(crate) fn encoded(bytes: &[u8]) -> Value {
    text(&base64(bytes))
}

pub(crate) fn object(fields: impl IntoIterator<Item = (String, Value)>) -> Value {
    Value::Object(fields.into_iter().collect())
}

/// A sealed entry of the samples with this label.
pub(crate) fn sample_sealed(label: &str) -> Value {
    let part = |name: &str| {
        (
            name.to_owned(),
            encoded(format!("{name} {label}").as_bytes()),
        )
    };
    let parts = ["envelope", "content", "shown", "signature"];
    object(parts.map(part))
}

/// The sealed entry that this key signs for this content. The envelope is the label.
pub(crate) fn real_sealed(key: &PhoneKey, label: &str, content: &[u8]) -> Value {
    let shown = shown();
    let signed = SignedBytes::new(&cell(), content, shown.as_bytes());
    let parts = [
        ("envelope", encoded(label.as_bytes())),
        ("content", encoded(content)),
        ("shown", encoded(shown.as_bytes())),
        ("signature", encoded(&key.sign(signed.as_bytes()))),
    ];
    object(parts.map(|(name, value)| (name.to_owned(), value)))
}

/// The evidence of a finger on the phone of the caller.
pub(crate) fn real_evidence(key: &PhoneKey, content: &[u8]) -> Value {
    let shown = shown();
    let signed = SignedBytes::new(&cell(), content, shown.as_bytes());
    let signature: [u8; 64] = key.sign(signed.as_bytes()).try_into().unwrap();
    let mut object = proofs::Object::new();
    for (name, value) in [
        ("method", "signature".to_owned()),
        ("content", String::from_utf8(content.to_vec()).unwrap()),
        ("shown", shown),
        ("challenge", Word::write(&signed.challenge())),
        ("signature", Word::write(&PhoneSignature::from(signature))),
        ("key", key.thumbprint()),
        ("device", PHONE.to_owned()),
    ] {
        object.put(name, proofs::Value::Text(value)).unwrap();
    }
    encoded(object.write().as_bytes())
}

pub(crate) fn sample_evidence(label: &str) -> Value {
    encoded(format!("evidence {label}").as_bytes())
}

pub(crate) fn soon(world: &World, seconds: i64) -> Instant {
    Instant::from_unix_millis(world.now().unix_millis() + seconds * 1000).unwrap()
}

/// What the PIN service says to one request of the module.
pub(crate) fn pin_case(operation: &str, request: &str, end: &str) -> String {
    format!(
        r#"{{ "name": "{operation}", "operation": "{operation}", "caller": "system",
        "request": {request}, {end} }}"#
    )
}

/// The same world with a PIN service that knows these requests.
pub(crate) fn with_pins(world: World, cases: &[String]) -> World {
    let (_, keys) = pin_service();
    let script = format!("[{}]", cases.join(","));
    world.again(PinFake::new(&script).unwrap(), keys)
}

/// A person with access and a trusted phone.
fn base(world: World) -> Staged {
    let (phone_key, approval_key) = (PhoneKey::new(), PhoneKey::new());
    let (party, device) = (row_id(PARTY), row_id(PHONE));
    let session = row_id(SESSION);
    world.write(&format!(
        "INSERT INTO identity.access (party_id) VALUES ('{party}'); {}; {}",
        phone_rows(PHONE, "My phone", (PASS, &phone_key, &approval_key)),
        session_rows(&session, Some(&device), PASS)
    ));
    let mut swaps = vec![
        (text(sample_id("ses", 1).as_str()), text(SESSION)),
        (text(DEVICE), text(PHONE)),
    ];
    swaps.push((
        text("2026-12-31T09:15:04.120Z"),
        text(&soon(&world, 30 * 86_400).to_string()),
    ));
    Staged {
        world,
        phone_key,
        approval_key,
        swaps,
        changes: 0,
        confirmed: None,
    }
}

/// An ID of the samples.
pub(crate) fn sample_id(prefix: &str, number: u8) -> String {
    format!("{prefix}_01m8qedc00e00800000000000{number}")
}

pub(crate) fn add_phone(
    world: &World,
    device: &str,
    name: &str,
    (pass, phone, approval): (&str, &PhoneKey, &PhoneKey),
) {
    world.write(&phone_rows(device, name, (pass, phone, approval)));
}

fn phone_rows(
    device: &str,
    name: &str,
    (pass, phone, approval): (&str, &PhoneKey, &PhoneKey),
) -> String {
    let (device, party) = (row_id(device), row_id(PARTY));
    let (phone_public, approval_public) = (hex(&phone.public()), hex(&approval.public()));
    let approval = approval.thumbprint();
    format!(
        "INSERT INTO identity.device (id, party_id, name, model, system, assurance,
             assurance_at, last_place, last_used_at)
         VALUES ('{device}', '{party}', '{name}', 'Model A', 'System 14', 2, now(),
             'Town, XX', now());
         INSERT INTO identity.device_key (thumbprint, public_key, kind, device_id, party_id,
             hardware_proof, enrolment) VALUES ('{pass}', decode('{phone_public}', 'hex'),
             'phone', '{device}', '{party}', 'proof', 'enrolment'),
             ('{approval}', decode('{approval_public}', 'hex'), 'approval', '{device}',
             '{party}', NULL, 'enrolment');
         UPDATE identity.device_key SET guard_state = 'entered' WHERE device_id = '{device}';
         UPDATE identity.device SET state = 'trusted', trusted_at = now(),
             trust_basis = '{{branch,pin}}' WHERE id = '{device}'"
    )
}

/// An active session of the app on a trusted phone, or of a browser without one.
pub(crate) fn add_session(world: &World, id: &str, device: Option<&str>, key: &str) {
    world.write(&session_rows(id, device, key));
}

fn session_rows(id: &str, device: Option<&str>, key: &str) -> String {
    let party = row_id(PARTY);
    let (device, channel, path, way) = match device {
        Some(device) => (format!("'{device}'"), "app", "known_device", "device"),
        None => ("NULL".to_owned(), "business", "web", "code"),
    };
    format!(
        "INSERT INTO identity.session (id, party_id, device_id, channel, path, state,
             expires_at)
         VALUES ('{id}', '{party}', {device}, '{channel}', '{path}', 'starting',
             now() + interval '30 days');
         UPDATE identity.session SET state = 'active', key = '{key}', way = '{way}',
             signed_in_at = now(), sign_in_evidence = decode(md5('{id}'), 'hex'),
             place = 'Town, XX', last_token_at = now() WHERE id = '{id}'"
    )
}

/// A statement that no role of the module may write, behind the back of the guard.
pub(crate) fn behind<P>(world: &World<P>, table: &str, statement: &str) {
    let off = format!("ALTER TABLE identity.{table} DISABLE TRIGGER USER");
    let on = format!("ALTER TABLE identity.{table} ENABLE TRIGGER USER");
    let done = world.db.psql("postgres", &[&off, statement, &on]);
    done.unwrap();
}

/// The situation of this name, as the operation needs it.
pub(crate) async fn situation(given: &str, operation: &str) -> Staged {
    let staged = base(World::new().await);
    let staged = stage_signin::sign_in(staged, given, operation).await;
    let staged = stage_signin::sessions(staged, given, operation).await;
    let staged = stage_approvals::approvals(staged, given, operation).await;
    let mut staged = stage_persons::persons(staged, given, operation).await;
    if operation == "ReplaceKey" {
        staged = new_keys(staged);
    }
    staged.changes = changes(&staged.world);
    staged
}

/// The name of the operation, with a mark where this request needs a recovery beside it.
pub(crate) fn shape(operation: &str, request: &Value) -> String {
    let proof = |name: &str| request.pointer(&format!("/proof/{name}")).is_some();
    let in_person = request
        .pointer("/proof/request/source")
        .and_then(Value::as_str)
        == Some("IDENTITY_PROOF_SOURCE_IN_PERSON");
    if operation == "AddProof" && (in_person || proof("face") || proof("confirmation")) {
        format!("{operation}+recovery")
    } else {
        operation.to_owned()
    }
}

/// The new keys of the samples, and the evidence with which the person confirmed the first.
fn new_keys(mut staged: Staged) -> Staged {
    let (new, other) = (PhoneKey::new(), PhoneKey::new());
    let binding = proofs::Binding {
        reference: proofs::Word::read(APPROVAL).unwrap(),
        until: proofs::Instant::from_millis(
            u64::try_from(soon(&staged.world, 120).unix_millis()).unwrap(),
        )
        .unwrap(),
    };
    let facts = proofs::PhoneAdd {
        model: proofs::Word::read("Model A").unwrap(),
        phone_key: proofs::Word::read(&staged.phone_key.thumbprint()).unwrap(),
        approval_key: Some(proofs::Word::read(&new.thumbprint()).unwrap()),
        first_envelope: None,
    };
    let content = proofs::content(&facts, &binding, proofs::Channel::App).unwrap();
    let purpose = content.act().purpose();
    let content = content.write().unwrap();
    let (service, keys) = pin_service();
    let pin = PinFake::new("[]").unwrap();
    staged.world = staged.world.again(pin, keys);
    let evidence = pin_evidence(&staged, &service, (content.as_bytes(), purpose));
    *staged.world.answers.evidence.lock().unwrap() = Some(evidence);
    staged.confirmed = Some(hex(proofs::Hash::of(content.as_bytes()).as_bytes()));
    for (sample, key) in [("YWsgMw==", new), ("YWsgNA==", other)] {
        staged.swaps.push((text(sample), encoded(&key.public())));
    }
    staged
}

/// What the phone and the PIN service sign where the PIN confirms this content.
fn pin_evidence(
    staged: &Staged,
    service: &PhoneKey,
    (content, purpose): (&[u8], PinPurpose),
) -> Vec<u8> {
    let shown = shown();
    let signed = SignedBytes::new(&cell(), content, shown.as_bytes());
    let millis = |at: u64| proofs::Instant::from_millis(at).unwrap();
    let proof = PinProof {
        subject: proofs::Word::read(PARTY).unwrap(),
        purpose,
        signed_hash: signed.hash(),
        channel: proofs::PinChannel::App,
        device: proofs::Word::read(PHONE).unwrap(),
        set_at: millis(1_000),
        set_by: proofs::PinWay::First,
    };
    let common = common("pin", staged.world.now(), 300_000);
    let kid = proofs::Word::read("pin-1").unwrap();
    let draft = Draft::new(Algorithm::Es256, &kid, &common, &proof).unwrap();
    let signed_by_service = service.sign(draft.bytes());
    let statement = draft.sign(&signed_by_service).unwrap();
    let signature: [u8; 64] = staged.phone_key.sign(signed.as_bytes()).try_into().unwrap();
    let mut object = proofs::Object::new();
    for (name, value) in [
        ("method", "pin".to_owned()),
        ("content", String::from_utf8(content.to_vec()).unwrap()),
        ("shown", shown),
        ("challenge", proofs::Word::write(&signed.challenge())),
        (
            "signature",
            proofs::Word::write(&PhoneSignature::from(signature)),
        ),
        ("key", staged.phone_key.thumbprint()),
        ("device", PHONE.to_owned()),
        ("pin_proof", statement.as_str().to_owned()),
    ] {
        object.put(name, proofs::Value::Text(value)).unwrap();
    }
    object.write().into_bytes()
}

/// The same call as the request layer builds it for this situation.
pub(crate) fn as_called(staged: &Staged, operation: &str, call: &Call) -> Option<Call> {
    let principal = call.principal();
    let evidence = principal.evidence();
    let signed_in = match (operation, principal.caller(), &staged.confirmed) {
        ("ReplaceKey", Caller::Customer, Some(content)) => {
            let shown = evidence.approval()?;
            let content = Hash::parse(content).unwrap();
            let (id, strength) = (shown.id(), shown.strength());
            let approved = Approved::proven(id, strength, shown.act().clone(), content);
            let session = evidence.session()?.clone();
            let (home, channel) = (principal.cell(), principal.channel());
            let person =
                Principal::person(home, channel, Caller::Customer, session, Some(approved));
            person?.on_device(principal.device()?)
        }
        // An agent acts at an outlet.
        ("ConfirmPerson", Caller::Agent, _) => {
            let outlet = EntityRef::parse(OUTLET).unwrap();
            principal.clone().acting(ActingFor::proven(outlet, []))
        }
        // Both members of staff have signed; the request layer hands the signatures on.
        ("ConfirmPerson" | "DecideRecovery", Caller::Staff, _) => {
            let one = |byte: u8| kit_contract::StaffSigned {
                content: b"the content that both sign".to_vec(),
                digest: [1; 32],
                nonce: [2; 32],
                credential: vec![byte],
                authenticator_data: vec![3; 37],
                client_data_json: b"{}".to_vec(),
                signature: vec![byte; 64],
            };
            principal.clone().with_staff_signatures([one(1), one(2)])
        }
        _ => return with_session(operation, call),
    };
    let mut again = Call::new(signed_in, call.deadline());
    if let Some(key) = call.key() {
        again = again.with_key(key.clone());
    }
    Some(again)
}

/// What the parts outside answer to this one request. A repeat finds the same.
pub(crate) fn before(staged: &Staged, operation: &str, request: &Value) {
    let answers = &staged.world.answers;
    let field = |name: &str| request.get(name).and_then(Value::as_str);
    if operation == "SwitchRole" {
        let acting = field("actingFor").unwrap_or_default();
        let right = acting.ends_with('1') || acting.ends_with('j');
        *answers.rights.lock().unwrap() = vec![right; 4];
    }
    if operation == "SetConfirmer" {
        let right = field("partyId").unwrap_or_default().ends_with('3');
        *answers.rights.lock().unwrap() = vec![right; 4];
    }
    // The owner of outlets knows none with this identifier.
    let receiver = field("receiverId").filter(|id| id.ends_with('9'));
    if operation == "CreatePayerCode" {
        *answers.no_receiver.lock().unwrap() = receiver.map(str::to_owned);
    }
    let check = request.pointer("/proof/face/checkRef");
    if check.and_then(Value::as_str) == Some("check-2") {
        *answers.face.lock().unwrap() = false;
    }
}

/// The position of the list of ends counts the transactions of the whole server, so situations
/// that are made beside this one move it on. Where nothing ended and it has not fallen back, it
/// reads as the one that was asked from.
pub(crate) fn settled(asked: Option<&Value>, answer: &mut Value) {
    let quiet = answer
        .get("ended")
        .and_then(Value::as_array)
        .is_none_or(Vec::is_empty);
    let number = |value: &Value| value.as_str().and_then(|text| text.parse::<u64>().ok());
    if let Some(asked) = asked
        && quiet
        && let Some(position) = answer.get_mut("position")
        && number(position)
            .zip(number(asked))
            .is_some_and(|(now, then)| now >= then)
    {
        position.clone_from(asked);
    }
}

/// Values that each run makes anew and no sample can name: the signed content.
pub(crate) fn normalise(operation: &str, answer: &mut Value) {
    let mut put = |name: &str, sample: &str| {
        if let Some(found) = answer.get_mut(name)
            && found.as_str().is_some_and(|found| found.len() > 40)
        {
            *found = encoded(sample.as_bytes());
        }
    };
    match operation {
        "PrepareApproval" => put("content", "content change"),
        "ScanWebCode" => put("content", "content sign_in"),
        "RegisterDevice" => put("content", "content phone_add"),
        _ => {}
    }
}

/// The settings of the situation, over the same parts.
pub(crate) fn settle(mut staged: Staged, settings: Settings) -> Staged {
    staged.world = staged.world.settle(settings);
    staged
}

/// The session of the caller has ended for this reason.
pub(crate) fn end_session(world: &World, reason: &str) {
    let session = row_id(SESSION);
    world.write(&format!(
        "UPDATE identity.session SET state = 'ended', end_reason = '{reason}',
             ended_at = now() WHERE id = '{session}'"
    ));
}

/// A request of a module that serves persons, at the preparation.
pub(crate) fn admitted_module<O: Declared>() -> Admitted<O> {
    admitted::<O>(Caller::System).unwrap()
}

/// Bytes as a request holds them.
pub(crate) fn binary(bytes: &[u8]) -> kit_contract::Base64 {
    kit_contract::Base64::parse(&base64(bytes)).unwrap()
}

/// A signed-in customer's request carries the session, whatever the operation asks for. The
/// suite leaves it out where the declaration names no approval (`AnswerApproval`,
/// `BlockAccess`), so it is added here, as the request layer does. No other operation is touched.
pub(crate) fn with_session(operation: &str, call: &Call) -> Option<Call> {
    let principal = call.principal();
    let declared_without = operation == "BlockAccess";
    let bare = principal.evidence().session().is_none();
    if !declared_without || !bare || principal.caller() != Caller::Customer {
        return None;
    }
    let session = Session::proven(
        SessionId::parse(SESSION).unwrap(),
        PartyId::parse(PARTY).unwrap(),
        Hash::parse(&"0".repeat(64)).unwrap(),
    );
    let (home, channel) = (principal.cell(), principal.channel());
    let signed_in = Principal::person(home, channel, Caller::Customer, session, None).unwrap();
    let signed_in = signed_in.on_device(principal.device().unwrap());
    let call_again = Call::new(signed_in, call.deadline());
    Some(match call.key() {
        Some(key) => call_again.with_key(key.clone()),
        None => call_again,
    })
}
