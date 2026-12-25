// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The completion: what ends with it, a stop between its steps, twice at once and an objection
//! while it runs.

use identity::{CompleteRecoveryRequest, IdentityConfirmation, IdentityError as E};
use identity::{IdentityPinEntries, IdentityRecovery};
use identity::{IdentityRecoveryCase as Case, IdentityRecoveryState as State, IdentitySealedPin};
use identity::{Settings, StartRecoveryRequest, op};
use kit_contract::{Halt, PersonalText};
use kit_ids::{ApprovalId, Instant};
use kit_jobs::Ran;
use proofs::SignedBytes;

use crate::newphone::{add_proof, face, register, start_by_number};
use crate::phone::{Phone, begin, row_id, trusted, unbase64};
use crate::pin::text;
use crate::recovery::{access_state, attempt, begin_recovery, by_person, events, look, stop};
use crate::recovery_person::{confirm_code, shown_code};
use crate::recovery_pin::{PinDouble, Recovering, SetAnswer, recovering};
use crate::recovery_wait::end_wait_time;
use crate::sessions::sign_in;
use crate::world::{DEVICE, PARTY, PhoneKey, World, cell, public, shown};

const OTHER_PHONE: &str = "01900000-0000-7000-8000-0000000000d2";

/// A sealed PIN over this content, signed with this key.
fn entry(key: &PhoneKey, content: &str, envelope: &[u8]) -> IdentitySealedPin {
    let shown = shown();
    let signed = SignedBytes::new(&cell(), content.as_bytes(), shown.as_bytes());
    IdentitySealedPin {
        envelope: text(envelope),
        content: text(content.as_bytes()),
        shown: text(shown.as_bytes()),
        signature: Some(text(&key.sign(signed.as_bytes()))),
        ussd_input: None,
        to_name: None,
    }
}

pub(crate) fn entries(key: &PhoneKey) -> IdentityPinEntries {
    IdentityPinEntries {
        first: entry(key, "first", b"envelope-1"),
        second: entry(key, "second", b"envelope-2"),
    }
}

pub(crate) async fn complete(
    world: &World<PinDouble>,
    approval_id: ApprovalId,
    entries: IdentityPinEntries,
) -> Result<IdentityRecovery, Halt<E>> {
    confirmed(world, approval_id, entries, None).await
}

async fn confirmed(
    world: &World<PinDouble>,
    approval_id: ApprovalId,
    entries: IdentityPinEntries,
    confirmation: Option<IdentityConfirmation>,
) -> Result<IdentityRecovery, Halt<E>> {
    let request = CompleteRecoveryRequest {
        approval_id,
        entries: Some(entries),
        confirmation,
    };
    let admitted = public::<op::CompleteRecovery>();
    let mut context = world.context();
    let done = world
        .sign_in
        .complete_recovery(&mut context, &admitted, request)
        .await;
    done.map(|answer| answer.recovery)
}

/// A second trusted phone, a session, a payer code and an open approval of the person.
async fn leftovers(world: &World<PinDouble>, phone: &Phone) {
    sign_in(world, phone).await;
    let party = row_id(PARTY);
    let write = |statement: String| {
        attempt(world, &statement).unwrap();
    };
    write(format!(
        "INSERT INTO identity.device (id, party_id) VALUES ('{OTHER_PHONE}', '{party}')"
    ));
    write(format!(
        "INSERT INTO identity.payer_code (approval_id, party_id, purpose, ceiling, content_hash,
         nonce, digits, digits_hash, scan_hash, max_tries, expires_at) VALUES
         (gen_random_uuid(), '{party}', 'balance_print', 0, sha256('c'), sha256('n'), 6,
         sha256('d'), sha256('s'), 1, now() + interval '5 minutes')"
    ));
    write(format!(
        "INSERT INTO identity.approval (id, reference, kind, subject, party_id, level,
         content_hash, expires_at) VALUES (gen_random_uuid(), 'leftover', 'change', 'a',
         '{party}', 'approve', sha256('c'), now() + interval '4 minutes')"
    ));
    write(
        "INSERT INTO identity.approval_state (approval_id, state)
         SELECT id, 'open' FROM identity.approval WHERE reference = 'leftover'"
            .to_owned(),
    );
}

/// What stands of the person: phones, sessions, payer codes, approvals and the cooling-off.
fn standing(world: &World<PinDouble>) -> String {
    let party = row_id(PARTY);
    world.db.ask(&format!(
        "SELECT concat_ws(' ',
          (SELECT count(*) FROM identity.device WHERE party_id = '{party}' AND state <> 'removed'),
          (SELECT count(*) FROM identity.session WHERE party_id = '{party}' AND state = 'active'),
          (SELECT count(*) FROM identity.payer_code WHERE party_id = '{party}'
              AND state = 'active'),
          (SELECT s.state FROM identity.approval_state AS s JOIN identity.approval AS a
              ON a.id = s.approval_id WHERE a.reference = 'leftover' ORDER BY s.no DESC LIMIT 1),
          (SELECT coalesce(security_event, '-') FROM identity.access WHERE party_id = '{party}'))"
    ))
}

const BEFORE: &str = "2 1 1 open -";
const AFTER: &str = "1 0 0 cancelled recovery";

/// A forgotten PIN on the registered phone, confirmed by staff with the shown code: ready.
pub(crate) async fn ready(world: &World<PinDouble>, phone: &Phone) -> ApprovalId {
    leftovers(world, phone).await;
    let (session, _) = begin(world).await;
    let found = by_person(world, Case::ForgottenPin, session).await.unwrap();
    let id = found.approval_id;
    let code = shown_code(world, session).await;
    confirm_code(world, &code).await.unwrap();
    assert_eq!(look(world, id).await.state, State::Ready);
    id
}

// Verifies: IDN-103, IDN-100.
#[tokio::test(flavor = "multi_thread")]
async fn a_completion_ends_everything_from_before_in_one_change() {
    let Recovering { world, told } = recovering(Settings::default()).await;
    let phone = trusted(&world);
    let id = ready(&world, &phone).await;
    assert_eq!(standing(&world), BEFORE);
    // A key that is not the phone's, or a content without a signature, sets nothing.
    let stranger = complete(&world, id, entries(&PhoneKey::new())).await;
    assert!(
        matches!(stranger, Err(Halt::Module(E::ProofInvalid))),
        "{stranger:?}"
    );
    assert!(told.set.lock().unwrap().is_empty());
    let done = complete(&world, id, entries(&phone.phone_key))
        .await
        .unwrap();
    assert_eq!(done.state, State::Completed);
    assert_eq!(standing(&world), AFTER);
    assert_eq!(events(&world, "recoveryCompleted"), "1");
    {
        let set = told.set.lock().unwrap();
        assert_eq!(set.len(), 1);
        assert_eq!(set[0].approval_id, Some(id));
        let kinds: Vec<_> = set[0]
            .proofs
            .iter()
            .map(|proof| proof.kind.code())
            .collect();
        assert_eq!(kinds, ["branch"]);
        assert!(set[0].proofs[0].proof.is_some());
    }
    // The PIN service gets what both members of staff signed, to check it itself.
    let kept = "SELECT convert_from(evidence, 'UTF8') FROM identity.recovery_confirmation";
    let kept = world.db.ask(kept);
    assert!(kept.starts_with(r#"{"content":""#), "{kept}");
    assert_eq!(kept.matches(';').count(), 8, "{kept}");
    // A repeat answers the same and does nothing more.
    let again = complete(&world, id, entries(&phone.phone_key))
        .await
        .unwrap();
    assert_eq!(again.state, State::Completed);
    assert_eq!(told.set.lock().unwrap().len(), 1);
    // The end of the removed phone is a job.
    let ends = "SELECT count(*) FROM identity.kit_jobs WHERE name = 'identity.EndPhone'";
    assert_eq!(world.db.ask(ends), "1");
}

// Verifies: IDN-103.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_between_the_steps_is_finished_before_the_person_is_served() {
    let Recovering { world, told } = recovering(Settings::default()).await;
    let phone = trusted(&world);
    let id = ready(&world, &phone).await;
    *told.set_answer.lock().unwrap() = SetAnswer::Unknown;
    let lost = complete(&world, id, entries(&phone.phone_key)).await;
    assert!(matches!(lost, Err(Halt::Unknown(_))), "{lost:?}");
    assert_eq!(standing(&world), BEFORE);
    // While the step is open no session, payer code or approval starts.
    for statement in [
        "UPDATE identity.session SET state = 'active' WHERE state = 'active'",
        "UPDATE identity.payer_code SET state = state WHERE state = 'active'",
    ] {
        let found = attempt(&world, statement);
        let refused =
            matches!(&found, Err(e) if e.contains("WC003: a recovery is being completed"));
        assert!(refused, "{statement}: {found:?}");
    }
    *told.set_answer.lock().unwrap() = SetAnswer::Done;
    let later = world.now().unix_millis() + 60_000;
    world.clock.set(Instant::from_unix_millis(later).unwrap());
    loop {
        match world.sign_in.run_job(&world.database).await.unwrap() {
            Some(Ran::Done) if look(&world, id).await.state == State::Completed => break,
            Some(_) => {}
            None => panic!("the step is left open"),
        }
    }
    assert_eq!(standing(&world), AFTER);
    assert_eq!(told.set.lock().unwrap().len(), 2);
}

// Verifies: IDN-103.
#[tokio::test(flavor = "multi_thread")]
async fn a_clear_refusal_of_the_pin_service_takes_the_mark_back() {
    let Recovering { world, told } = recovering(Settings::default()).await;
    let phone = trusted(&world);
    let id = ready(&world, &phone).await;
    *told.set_answer.lock().unwrap() = SetAnswer::Refused;
    assert!(
        complete(&world, id, entries(&phone.phone_key))
            .await
            .is_err()
    );
    let marked = "SELECT count(*) FROM identity.recovery WHERE completing_at IS NOT NULL";
    assert_eq!(world.db.ask(marked), "0");
    assert_eq!(standing(&world), BEFORE);
    // The next try is lost on the way: its own job finishes it.
    *told.set_answer.lock().unwrap() = SetAnswer::Unknown;
    assert!(
        complete(&world, id, entries(&phone.phone_key))
            .await
            .is_err()
    );
    *told.set_answer.lock().unwrap() = SetAnswer::Done;
    let later = world.now().unix_millis() + 60_000;
    world.clock.set(Instant::from_unix_millis(later).unwrap());
    while world
        .sign_in
        .run_job(&world.database)
        .await
        .unwrap()
        .is_some()
    {}
    assert_eq!(standing(&world), AFTER);
}

// Verifies: IDN-103.
#[tokio::test(flavor = "multi_thread")]
async fn two_completions_at_once_complete_once() {
    let Recovering { world, .. } = recovering(Settings::default()).await;
    let phone = trusted(&world);
    let id = ready(&world, &phone).await;
    let (first, second) = tokio::join!(
        complete(&world, id, entries(&phone.phone_key)),
        complete(&world, id, entries(&phone.phone_key)),
    );
    assert!(first.is_ok() || second.is_ok(), "{first:?} {second:?}");
    assert_eq!(standing(&world), AFTER);
    assert_eq!(events(&world, "recoveryCompleted"), "1");
}

// Verifies: IDN-101, IDN-103.
#[tokio::test(flavor = "multi_thread")]
async fn an_objection_while_the_step_is_open_stops_it_and_blocks() {
    let Recovering { world, told } = recovering(Settings::default()).await;
    let phone = trusted(&world);
    let id = ready(&world, &phone).await;
    *told.set_answer.lock().unwrap() = SetAnswer::Unknown;
    assert!(
        complete(&world, id, entries(&phone.phone_key))
            .await
            .is_err()
    );
    let stopped = stop(&world, &public::<op::StopRecovery>(), id)
        .await
        .unwrap();
    assert_eq!(stopped.state, State::Stopped);
    // The new PIN may be set already: nothing is served until a recovery.
    assert_eq!(access_state(&world), "blocked customer");
    *told.set_answer.lock().unwrap() = SetAnswer::Done;
    let late = complete(&world, id, entries(&phone.phone_key)).await;
    assert!(
        matches!(late, Err(Halt::Module(E::RecoveryNotPossible))),
        "{late:?}"
    );
    assert_eq!(told.set.lock().unwrap().len(), 1);
    assert_eq!(events(&world, "recoveryCompleted"), "0");
}

// Verifies: IDN-101, IDN-103.
#[tokio::test(flavor = "multi_thread")]
async fn a_completion_and_an_objection_at_the_same_moment_never_both_happen() {
    let Recovering { world, .. } = recovering(Settings::default()).await;
    let phone = trusted(&world);
    let id = ready(&world, &phone).await;
    let admitted = public::<op::StopRecovery>();
    let (done, stopped) = tokio::join!(
        complete(&world, id, entries(&phone.phone_key)),
        stop(&world, &admitted, id),
    );
    let state = look(&world, id).await.state;
    match state {
        State::Completed => {
            assert!(done.is_ok() && stopped.is_err(), "{done:?} {stopped:?}");
            assert_eq!(standing(&world), AFTER);
        }
        State::Stopped => {
            assert!(stopped.is_ok() && done.is_err(), "{done:?} {stopped:?}");
            assert_eq!(events(&world, "recoveryCompleted"), "0");
        }
        other => panic!("{other:?}"),
    }
}

/// A recovery of phone and number on a new phone, up to `ready`.
async fn ready_on_new_phone(world: &World<PinDouble>) -> (ApprovalId, Phone) {
    let (session, _) = start_by_number(world, crate::newphone::NUMBER).await;
    let keys = Phone {
        phone_key: PhoneKey::new(),
        approval_key: PhoneKey::new(),
    };
    register(world, session, &keys).await.unwrap();
    let request = StartRecoveryRequest {
        case: Case::LostPhoneAndNumber,
        session_id: Some(session),
        party_id: None,
        new_phone: Some(PersonalText::new("+999700000055".to_owned())),
    };
    let found = begin_recovery(world, &public(), request).await.unwrap();
    let id = found.approval_id;
    add_proof(world, session, face()).await.unwrap();
    let code = shown_code(world, session).await;
    confirm_code(world, &code).await.unwrap();
    assert_eq!(look(world, id).await.state, State::Waiting);
    let early = complete(world, id, entries(&keys.phone_key)).await;
    assert!(
        matches!(early, Err(Halt::Module(E::RecoveryWaiting { .. }))),
        "{early:?}"
    );
    end_wait_time(world);
    while look(world, id).await.state != State::Ready {
        assert!(
            world
                .sign_in
                .run_job(&world.database)
                .await
                .unwrap()
                .is_some()
        );
    }
    // The program's clock stood ahead only to make the jobs due.
    world.clock.set(kit_ids::Clock::now(&kit_ids::SystemClock));
    (id, keys)
}

/// The confirmation of the keys over the content that the recovery shows.
async fn keys_confirmed(
    world: &World<PinDouble>,
    id: ApprovalId,
    key: &PhoneKey,
) -> IdentityConfirmation {
    let content = unbase64(look(world, id).await.content.as_str());
    let content = String::from_utf8(content).unwrap();
    IdentityConfirmation::SealedPin(entry(key, &content, b"envelope-3"))
}

// Verifies: IDN-103, IDN-026, IDN-101.
#[tokio::test(flavor = "multi_thread")]
async fn a_new_phone_and_number_replace_the_old_ones_after_the_wait() {
    let Recovering { world, told } = recovering(Settings::default()).await;
    let phone = trusted(&world);
    sign_in(&world, &phone).await;
    let (id, keys) = ready_on_new_phone(&world).await;
    assert!(told.set.lock().unwrap().is_empty());
    // Without the confirmation of its keys, or with one of other keys, a phone gets nothing.
    let without = complete(&world, id, entries(&keys.phone_key)).await;
    assert!(without.is_err(), "{without:?}");
    let other = keys_confirmed(&world, id, &PhoneKey::new()).await;
    let other = confirmed(&world, id, entries(&keys.phone_key), Some(other)).await;
    assert!(
        matches!(other, Err(Halt::Module(E::ProofInvalid))),
        "{other:?}"
    );
    let loose = IdentityConfirmation::SealedPin(entry(&keys.phone_key, "other", b"e"));
    let loose = confirmed(&world, id, entries(&keys.phone_key), Some(loose)).await;
    assert!(
        matches!(loose, Err(Halt::Module(E::ProofInvalid))),
        "{loose:?}"
    );
    assert!(told.set.lock().unwrap().is_empty());
    // A refused PIN takes the mark back and nothing has changed here.
    *told.check_answer.lock().unwrap() = SetAnswer::Refused;
    let shown = keys_confirmed(&world, id, &keys.phone_key).await;
    let refused = confirmed(&world, id, entries(&keys.phone_key), Some(shown.clone())).await;
    assert!(refused.is_err());
    assert_eq!(look(&world, id).await.state, State::Ready);
    *told.check_answer.lock().unwrap() = SetAnswer::Done;
    let done = confirmed(&world, id, entries(&keys.phone_key), Some(shown)).await;
    assert_eq!(done.unwrap().state, State::Completed);
    let phones = format!(
        "SELECT string_agg(state || ' ' || coalesce(removed_reason, '-'), ', ' ORDER BY state)
         FROM identity.device WHERE party_id = '{}'",
        row_id(PARTY)
    );
    assert_eq!(world.db.ask(&phones), "removed recovery, trusted -");
    let old = format!(
        "SELECT state FROM identity.device WHERE id = '{}'",
        row_id(DEVICE)
    );
    assert_eq!(world.db.ask(&old), "removed");
    let keys_entered = "SELECT count(*) FROM identity.device_key
        WHERE ended_at IS NULL AND guard_state = 'entered'";
    assert_eq!(world.db.ask(keys_entered), "2");
    assert_eq!(*world.answers.numbers.lock().unwrap(), ["changed"]);
    let kept = "SELECT count(*) FROM identity.recovery WHERE new_phone IS NOT NULL";
    assert_eq!(world.db.ask(kept), "0");
    let active = "SELECT count(*) FROM identity.session WHERE state = 'active'";
    assert_eq!(world.db.ask(active), "0");
    let asked = told.checked.lock().unwrap();
    assert_eq!(asked.last().unwrap().approval_id, Some(id));
}
