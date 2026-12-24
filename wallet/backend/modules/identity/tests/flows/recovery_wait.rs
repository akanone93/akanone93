// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The waiting time of a recovery: who starts it, that it is told twice and that an objection
//! ends it.

use identity::{IdentityError as E, IdentityRecoveryCase as Case, IdentityRecoveryState as State};
use identity::{Settings, Sim, op};
use kit_contract::Halt;
use kit_ids::{ApprovalId, Instant};
use kit_jobs::Ran;

use crate::newphone::{NUMBER, add_proof, face, register, start_by_number};
use crate::phone::{Phone, row_id, trusted};
use crate::recovery::{access_state, attempt, branch, by_person, by_staff, events, look, stop};
use crate::recovery_pin::{PinDouble, Recovering, recovering};
use crate::world::{PhoneKey, World, public};

/// A recovery of a lost phone on a new one, with its keys registered and a confirmation of a
/// branch already written, so that only the face check and the wait are missing.
pub(crate) async fn lost_phone(
    world: &World<PinDouble>,
) -> (ApprovalId, kit_ids::SessionId, Phone) {
    let (session, _) = start_by_number(world, NUMBER).await;
    let keys = Phone {
        phone_key: PhoneKey::new(),
        approval_key: PhoneKey::new(),
    };
    register(world, session, &keys).await.unwrap();
    let found = by_person(world, Case::LostPhone, session).await.unwrap();
    (found.approval_id, session, keys)
}

fn confirmed(world: &World<PinDouble>, id: ApprovalId) {
    // Bound by hand, as a face check would do it: the confirmation needs a person.
    let bind = format!(
        "UPDATE identity.recovery SET party_id = '{}' WHERE id = '{}' AND party_id IS NULL",
        row_id(crate::world::PARTY),
        row_id(&id.to_string())
    );
    attempt(world, &bind).unwrap();
    attempt(world, &branch(&row_id(&id.to_string()))).unwrap();
}

fn hours(world: &World<PinDouble>, from: Instant) -> i64 {
    (from.unix_millis() - world.now().unix_millis()) / 3_600_000
}

fn open_jobs(world: &World<PinDouble>) -> String {
    world.db.ask(
        "SELECT count(*) FROM identity.kit_jobs WHERE state = 'open' AND name LIKE '%Recovery%'",
    )
}

// Verifies: IDN-101, IDN-100.
// Example: IDN-101/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_set_that_misses_only_the_wait_starts_it_and_an_objection_blocks() {
    let Recovering { world, told } = recovering(Settings::default()).await;
    let _phone = trusted(&world);
    let (id, session, _) = lost_phone(&world).await;
    confirmed(&world, id);
    add_proof(&world, session, face()).await.unwrap();
    let shown = look(&world, id).await;
    assert_eq!(shown.state, State::Waiting);
    // The longer of the setting and the clock of the PIN service.
    assert!((23..=24).contains(&hours(&world, shown.wait_until.unwrap())));
    assert_eq!(*told.opened.lock().unwrap(), [id]);
    assert_eq!(events(&world, "recoveryWaiting"), "1");
    assert_eq!(open_jobs(&world), "2");
    // Nothing moves before its time, whatever is tried.
    add_proof(&world, session, face()).await.unwrap();
    assert_eq!(world.sign_in.run_job(&world.database).await.unwrap(), None);
    assert_eq!(look(&world, id).await.state, State::Waiting);

    // The objection from the old phone.
    let stopped = stop(&world, &public::<op::StopRecovery>(), id)
        .await
        .unwrap();
    assert_eq!(stopped.state, State::Stopped);
    assert_eq!(access_state(&world), "blocked customer");
    assert_eq!(*told.stopped.lock().unwrap(), [id]);
    assert_eq!(events(&world, "recoveryStopped"), "1");
    // A later run of the jobs takes it nowhere.
    end_wait_time(&world);
    while world.sign_in.run_job(&world.database).await.unwrap() == Some(Ran::Done) {}
    assert_eq!(look(&world, id).await.state, State::Stopped);
    let refused = by_person(&world, Case::LostPhone, session).await;
    assert!(
        matches!(
            refused,
            Err(Halt::Module(E::SignInFailed | E::RecoveryOpen { .. }))
        ),
        "{refused:?}"
    );
}

/// Lets the waiting time be over, which no writer of the module can do.
pub(crate) fn end_wait_time(world: &World<PinDouble>) {
    let admin = |statements: &[&str]| world.db.psql("postgres", statements).unwrap();
    admin(&["ALTER TABLE identity.recovery DISABLE TRIGGER guard"]);
    admin(&[
        "BEGIN",
        "SELECT kit.open_cause('test', sha256('a'), 'identity.StartSignIn',
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)",
        "UPDATE identity.recovery SET waiting_since = now() - interval '25 hours',
             wait_until = now() - interval '1 second' WHERE wait_until IS NOT NULL",
        "COMMIT",
    ]);
    admin(&["ALTER TABLE identity.recovery ENABLE ALWAYS TRIGGER guard"]);
    let later = world.now().unix_millis() + 26 * 3_600_000;
    world.clock.set(Instant::from_unix_millis(later).unwrap());
}

// Verifies: IDN-101.
#[tokio::test(flavor = "multi_thread")]
async fn after_the_wait_the_job_takes_the_recovery_on() {
    let Recovering { world, told } = recovering(Settings::default()).await;
    let _phone = trusted(&world);
    let (id, session, _) = lost_phone(&world).await;
    confirmed(&world, id);
    add_proof(&world, session, face()).await.unwrap();
    end_wait_time(&world);
    for _ in 0..2 {
        assert_eq!(
            world.sign_in.run_job(&world.database).await.unwrap(),
            Some(Ran::Done)
        );
    }
    assert_eq!(look(&world, id).await.state, State::Ready);
    // Told at the start and again on the way, never twice for the PIN service.
    assert_eq!(events(&world, "recoveryWaiting"), "2");
    assert_eq!(told.opened.lock().unwrap().len(), 1);
    assert_eq!(open_jobs(&world), "0");
}

// Verifies: IDN-101.
#[tokio::test(flavor = "multi_thread")]
async fn without_a_readable_waiting_time_nothing_waits_and_nothing_completes() {
    let unreadable = Settings {
        recovery_wait_seconds: None,
        ..Settings::default()
    };
    let Recovering { world, told } = recovering(unreadable).await;
    let _phone = trusted(&world);
    let (id, session, _) = lost_phone(&world).await;
    confirmed(&world, id);
    assert!(add_proof(&world, session, face()).await.is_err());
    assert_eq!(look(&world, id).await.state, State::Proving);
    assert!(told.opened.lock().unwrap().is_empty());
}

// Verifies: IDN-101, IDN-107.
#[tokio::test(flavor = "multi_thread")]
async fn a_silent_service_or_risk_moves_nothing_and_a_refusal_of_risk_ends_it() {
    let Recovering { world, told } = recovering(Settings::default()).await;
    let _phone = trusted(&world);
    let (id, session, _) = lost_phone(&world).await;
    confirmed(&world, id);
    *told.silent.lock().unwrap() = true;
    assert!(add_proof(&world, session, face()).await.is_err());
    assert_eq!(look(&world, id).await.state, State::Proving);
    *told.silent.lock().unwrap() = false;
    *world.answers.risk.lock().unwrap() = None;
    assert!(add_proof(&world, session, face()).await.is_err());
    assert_eq!(look(&world, id).await.state, State::Proving);
    *world.answers.risk.lock().unwrap() = Some(false);
    // The end of the recovery ends its sign-in with it, and the answer says only that.
    let ended = add_proof(&world, session, face()).await;
    assert!(
        matches!(ended, Err(Halt::Module(E::SignInFailed))),
        "{ended:?}"
    );
    let shown = look(&world, id).await;
    assert_eq!(shown.state, State::Refused);
    assert_eq!(shown.end_reason.unwrap().as_str(), "risk");
    // It never waited: nothing is blocked.
    assert_eq!(access_state(&world), "open -");
}

// Verifies: IDN-100, IDN-105.
#[tokio::test(flavor = "multi_thread")]
async fn a_face_check_names_the_person_and_one_person_has_one_recovery() {
    let Recovering { world, .. } = recovering(Settings::default()).await;
    let _phone = trusted(&world);
    let (id, session, _) = lost_phone(&world).await;
    assert_eq!(events(&world, "recoveryStarted"), "0");
    add_proof(&world, session, face()).await.unwrap();
    assert_eq!(events(&world, "recoveryStarted"), "1");
    assert_eq!(look(&world, id).await.state, State::Proving);
    // The content names the keys of the waiting phone, not only the recovery.
    let without = crate::phone::base64(id.to_string().as_bytes());
    assert_ne!(look(&world, id).await.content.as_str(), without);

    let (second, _) = start_by_number(&world, NUMBER).await;
    let keys = Phone {
        phone_key: PhoneKey::new(),
        approval_key: PhoneKey::new(),
    };
    register(&world, second, &keys).await.unwrap();
    let other = by_person(&world, Case::LostPhone, second).await.unwrap();
    let refused = add_proof(&world, second, face()).await;
    let Err(Halt::Module(E::RecoveryOpen { recovery_id, .. })) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(recovery_id, id);
    assert_eq!(look(&world, other.approval_id).await.state, State::Proving);
    let bound = "SELECT count(*) FROM identity.recovery WHERE party_id IS NOT NULL";
    assert_eq!(world.db.ask(bound), "1");
}

// Verifies: IDN-023, IDN-100.
#[tokio::test(flavor = "multi_thread")]
async fn a_number_whose_sim_has_changed_since_the_code_counts_for_nothing() {
    let Recovering { world, .. } = recovering(Settings::default()).await;
    let _phone = trusted(&world);
    let (id, session, _) = lost_phone(&world).await;
    crate::newphone::code(&world, session).await;
    confirmed(&world, id);
    // The number was taken over after the code: the set with the number is not believed.
    *world.answers.sim.lock().unwrap() = Some(Sim {
        changed_at: Some(world.now()),
    });
    assert!(add_proof(&world, session, face()).await.is_err());
    assert_eq!(look(&world, id).await.state, State::Proving);
    *world.answers.sim.lock().unwrap() = None;
    assert!(add_proof(&world, session, face()).await.is_err());
    assert_eq!(look(&world, id).await.state, State::Proving);
}

// Verifies: IDN-105.
#[tokio::test(flavor = "multi_thread")]
async fn many_starts_at_once_give_one_recovery() {
    let Recovering { world, .. } = recovering(Settings::default()).await;
    let _phone = trusted(&world);
    let (first, second, third, fourth) = tokio::join!(
        by_staff(&world, Case::ForgottenPin),
        by_staff(&world, Case::ForgottenPin),
        by_staff(&world, Case::ForgottenPin),
        by_staff(&world, Case::ForgottenPin),
    );
    let done = [first, second, third, fourth];
    assert_eq!(
        done.iter().filter(|answer| answer.is_ok()).count(),
        1,
        "{done:?}"
    );
    assert_eq!(world.db.ask("SELECT count(*) FROM identity.recovery"), "1");
}
