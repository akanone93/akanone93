// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The situations of blocks, recoveries, confirmers and USSD for the checks of the interface.

use identity::{
    IdentityProof, IdentityProofRequest, IdentityProofSource, IdentityRecoveryCase, Settings,
    StartRecoveryRequest, StopState, op,
};

use crate::newphone::{NUMBER, add_proof, start_by_number};
use crate::phone::row_id;
use crate::stage::{Staged, encoded, object, pin_case, sample_id, settle, text, with_pins};
use crate::stage_signin::{face_of, name, register};
use crate::ussd::{answering, dialled, gateway, page_for, said};
use crate::world::{PARTY, World};
use kit_contract::Wire;
use kit_ids::SessionId;
use proofs::{PinChannel, PinPurpose};

const OTHER: &str = "pty_01jv000000e00800000000000b";
const OUTLET: &str = "agt_01m8qedc00e008000000000001";
const STAFF: &str = "stf_01jv000000e00800000000000b";
const LINE: &str = "operator-session-1";
const NUMBER_OF_SAMPLE: &str = "+99955500101";

/// The situations of persons, recoveries and USSD.
pub(crate) async fn persons(mut staged: Staged, given: &str, operation: &str) -> Staged {
    match given {
        "the access is blocked" if operation != "CompleteSignIn" => block(&staged.world),
        "a stop order covers the person" => {
            block(&staged.world);
            let stopped = StopState {
                stopped: identity::Stopped::Full,
                level: identity::ServiceLevel::Normal,
            };
            *staged.world.answers.stops.lock().unwrap() = Some(stopped);
        }
        "a recovery waits" => recovery(&staged.world, "lost_phone", "waiting", None),
        "a recovery is in the review" => {
            recovery(
                &staged.world,
                "forgotten_pin",
                "review",
                Some("gen_random_uuid()"),
            );
        }
        "the same person has started the recovery" => {
            let staff = format!("'{}'", row_id(STAFF));
            recovery(&staged.world, "forgotten_pin", "review", Some(&staff));
        }
        "a recovery of a forgotten PIN is ready"
        | "the PIN service does not accept the proofs of the recovery" => {
            recovery(&staged.world, "forgotten_pin", "ready", None);
        }
        "a person shows a code" => person_code(&mut staged).await,
        "an agent confirms persons" => confirmers(&staged.world),
        "the number was changed as often as allowed" => {
            let party = row_id(PARTY);
            staged.world.write(&format!(
                "INSERT INTO identity.phone_change (action_key, party_id, number_hash)
                 VALUES (gen_random_uuid(), '{party}', sha256('one'))"
            ));
        }
        "a further phone was trusted today" if operation == "ChangePhone" => {
            staged.world.write(
                "UPDATE identity.access SET cooling_off_until = now() + interval '75600 seconds',
                 security_event = 'new_device', security_event_at = now()",
            );
        }
        _ => {}
    }
    match operation {
        "SetConfirmer" => {
            // The agent to enter has access to the wallet.
            let party = row_id("pty_01m8qedc00e008000000000003");
            staged.world.write(&format!(
                "INSERT INTO identity.access (party_id) VALUES ('{party}')"
            ));
            if given.is_empty() {
                staged = agents(staged);
            }
        }
        "ConfirmPerson" => staged = agents(staged),
        "ExpectPerson" => return expecting(staged),
        "StartUssdSession" => ussd_start(&mut staged, given),
        "VerifyUssdPin" if given.starts_with("a USSD session") => {
            ussd_line(&mut staged).await;
            return ussd_pin(staged, given);
        }
        _ => {}
    }
    staged
}

fn block(world: &World) {
    world.write("UPDATE identity.access SET state = 'blocked', blocked_by = 'staff'");
}

/// A recovery of the person in this state, with the confirmation of a branch.
fn recovery(world: &World, case: &str, state: &str, starter: Option<&str>) {
    let (id, session) = (row_id(&sample_id("apr", 3)), row_id(&sample_id("ses", 2)));
    let party = row_id(PARTY);
    let starter = starter.unwrap_or("NULL");
    world.write(&format!(
        "INSERT INTO identity.session (id, channel, path, state, expires_at)
         VALUES ('{session}', 'app', 'recovery', 'starting', now() + interval '30 minutes');
         INSERT INTO identity.recovery (id, kind, party_id, session_id, started_by, expires_at)
         VALUES ('{id}', '{case}', '{party}', '{session}', {starter},
             now() + interval '14 days');
         INSERT INTO identity.recovery_confirmation (recovery_id, kind, confirmer, second,
             document_kind, evidence, expires_at)
         VALUES ('{id}', 'branch', gen_random_uuid(), gen_random_uuid(), 'passport', 'x',
             now() + interval '30 minutes')"
    ));
    let added = match state {
        "waiting" => ", waiting_since = now(), wait_until = now() + interval '1 day'",
        "review" => ", needs_review = true",
        _ => "",
    };
    world.write(&format!(
        "UPDATE identity.recovery SET state = '{state}'{added} WHERE id = '{id}'"
    ));
}

/// A person who has lost the phone shows a code to somebody who may confirm.
async fn person_code(staged: &mut Staged) {
    let other = row_id(OTHER);
    staged.world.write(&format!(
        "INSERT INTO identity.access (party_id) VALUES ('{other}')"
    ));
    OTHER.clone_into(&mut staged.world.answers.person.lock().unwrap());
    let (session, _) = start_by_number(&staged.world, NUMBER).await;
    let request = StartRecoveryRequest {
        case: IdentityRecoveryCase::LostPhone,
        session_id: Some(session),
        party_id: None,
        new_phone: None,
    };
    let admitted = crate::world::public::<op::StartRecovery>();
    let mut context = staged.world.context();
    let sign_in = &staged.world.sign_in;
    let begun = sign_in
        .start_recovery(&mut context, &admitted, request)
        .await;
    let recovery = begun.unwrap().recovery.approval_id.to_string();
    name(staged, &sample_id("apr", 3), &recovery);
    register(staged, session).await;
    face_of(&staged.world, session).await;
    let source = IdentityProof::Request(IdentityProofRequest {
        source: IdentityProofSource::InPerson,
    });
    let shown = add_proof(&staged.world, session, source).await.unwrap();
    let digits = shown.progress.person_code.unwrap().digits;
    staged.swaps.push((text("58201734"), text(digits.as_str())));
    let none = if digits.as_str() == "00000000" {
        "00000001"
    } else {
        "00000000"
    };
    staged.swaps.push((text("00000000"), text(none)));
    *staged.world.answers.evidence.lock().unwrap() = Some(b"the confirmation".to_vec());
    let (agent, outlet) = (row_id(PARTY), row_id(OUTLET));
    confirmer(&staged.world, &agent, &outlet);
}

fn confirmer(world: &World, party: &str, outlet: &str) {
    world.write(&format!(
        "INSERT INTO identity.confirmer (party_id, outlet_id, state, changed_by, second)
         VALUES ('{party}', '{outlet}', 'active', gen_random_uuid(), gen_random_uuid())"
    ));
}

fn confirmers(world: &World) {
    let party = row_id("pty_01m8qedc00e008000000000003");
    confirmer(world, &party, &row_id(OUTLET));
}

/// The institution lets agents confirm persons.
fn agents(staged: Staged) -> Staged {
    let settings = Settings {
        agents_confirm: true,
        ..Settings::default()
    };
    settle(staged, settings)
}

/// The PIN service that takes note of the persons of the samples.
fn expecting(mut staged: Staged) -> Staged {
    let child = format!(r#", "guardianId": "{PARTY}""#);
    let cases = [("2", ""), ("4", child.as_str())].map(|(n, guardian)| {
        let party = format!(r#""partyId": "pty_01m8qedc00e00800000000000{n}""#);
        let request = format!("{{{party}{guardian}}}");
        let answer = format!(r#""answer": {{{party}}}"#);
        pin_case("ExpectPerson", &request, &answer)
    });
    staged.world = with_pins(staged.world, &cases);
    staged
}

/// The page that the line has typed its PIN into, and what the PIN service says to it.
fn ussd_pin(mut staged: Staged, given: &str) -> Staged {
    let id = staged
        .world
        .db
        .ask("SELECT id FROM identity.session WHERE channel = 'ussd'");
    let digits = id.trim().replace('-', "");
    let bytes = u128::from_str_radix(&digits, 16).unwrap().to_be_bytes();
    let session = SessionId::from_bytes(bytes).unwrap();
    let real = page_for(&staged.world, session, LINE, 110);
    let part = |name: &str, label: &str| (name.to_owned(), encoded(label.as_bytes()));
    let sample = object([
        part("envelope", "envelope view"),
        part("content", "content view"),
        part("shown", "shown view"),
        part("ussdInput", "statement secret view"),
    ]);
    staged.swaps.push((sample, real.write()));
    let purpose = (PinPurpose::View, PinChannel::Ussd);
    staged.world = if given.ends_with("the PIN is wrong") {
        let request = format!(
            r#"{{"partyId": "{PARTY}", "purpose": "PIN_PURPOSE_VIEW",
            "maker": {{"ussdInput": "{}"}},
            "envelope": {{"envelope": "{}", "content": "{}", "shown": "{}"}}}}"#,
            real.ussd_input.as_ref().unwrap().as_str(),
            real.envelope.as_str(),
            real.content.as_str(),
            real.shown.as_str(),
        );
        let end = r#""refusal": {"code": "WLT-1358", "values": {"attemptsLeft": 4}}"#;
        with_pins(staged.world, &[pin_case("CheckPin", &request, end)])
    } else {
        answering(staged.world, &real, purpose)
    };
    staged
}

/// What the gateway says of a number that has dialled.
fn ussd_start(staged: &mut Staged, given: &str) {
    let number = if given == "nobody has this number" {
        "+99955500102"
    } else {
        NUMBER_OF_SAMPLE
    };
    let world = &staged.world;
    let statement = said(world, gateway(world), &dialled(LINE, number));
    staged
        .swaps
        .push((encoded(b"statement start"), encoded(statement.as_bytes())));
}

/// A line that the number of the person has dialled.
async fn ussd_line(staged: &mut Staged) {
    let world = &staged.world;
    let statement = said(world, gateway(world), &dialled(LINE, NUMBER_OF_SAMPLE));
    let request = identity::StartUssdSessionRequest {
        statement: crate::pin::text(statement.as_bytes()),
        phone: kit_contract::PersonalText::new(NUMBER_OF_SAMPLE.to_owned()),
        extra_input: false,
    };
    let admitted = crate::stage::admitted_module::<op::StartUssdSession>();
    let mut context = world.context();
    let begun = world
        .sign_in
        .start_ussd_session(&mut context, &admitted, request)
        .await;
    let session = begun.unwrap().session_id.unwrap().to_string();
    name(staged, &sample_id("ses", 4), &session);
}
