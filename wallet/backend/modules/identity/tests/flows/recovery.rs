// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Recovery: its start, the objection, the decision and what the database refuses, written as
//! the role of the module.

use identity::{DecideRecoveryRequest, GetRecoveryRequest, IdentityError as E, IdentityProofKind};
use identity::{IdentityRecovery, IdentityRecoveryCase as Case, IdentityRecoveryState as State};
use identity::{IdentityReviewDecision, StartRecoveryRequest};
use identity::{StopRecoveryRequest, op};
use kit_contract::testing::{OTHER_STAFF, STAFF, admitted};
use kit_contract::{Admitted, Call, Caller, Code, Declared, Halt, PersonalText, Principal};
use kit_contract::{NoStore, Signed, UuidText};
use kit_ids::{ApprovalId, PartyId, SessionId, StaffId};
use pin::PinApi;

use crate::newphone::{NUMBER, start_by_number};
use crate::phone::{begin, row_id, trusted};
use crate::world::{CELL, PARTY, World, public};

pub(crate) const UNKNOWN_NUMBER: &str = "+999700000099";
const SECOND: &str = "01900000-0000-7000-8000-0000000000a2";

/// A change written as the role of the module; its refusal as text.
pub(crate) fn attempt<P: PinApi<Store = NoStore>>(
    world: &World<P>,
    statement: &str,
) -> Result<String, String> {
    let cause = "SELECT kit.open_cause('test', sha256('a'), 'identity.StartSignIn', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let role = "SET LOCAL ROLE identity_write";
    let statements = ["BEGIN", cause, role, statement, "COMMIT"];
    world.db.psql("identity", &statements)
}

/// The database refuses the change for exactly this reason.
pub(crate) fn refuses<P: PinApi<Store = NoStore>>(
    world: &World<P>,
    statement: &str,
    expected: &str,
) {
    let found = attempt(world, statement);
    let fits = matches!(&found, Err(error) if error.contains(expected));
    assert!(fits, "{statement}: {found:?}");
}

pub(crate) fn party() -> String {
    row_id(PARTY)
}

pub(crate) fn start(case: Case, session: SessionId) -> StartRecoveryRequest {
    StartRecoveryRequest {
        case,
        session_id: Some(session),
        party_id: None,
        new_phone: None,
    }
}

/// A request of this member of staff with a second one.
pub(crate) fn staff_two<O: Declared>(first: &str, second: &str) -> Admitted<O> {
    let staff = |id: &str| StaffId::parse(id).unwrap();
    let permissions = O::OPERATION
        .of_staff()
        .map(|name| Code::parse(name).unwrap());
    let signed = Signed::proven(staff(first), permissions)
        .proven_twice(staff(second))
        .unwrap()
        .with_reason(PersonalText::new("a reason".to_owned()));
    let cell = kit_ids::CellId::parse(CELL).unwrap();
    let until = kit_ids::Instant::from_unix_millis(4_102_444_800_000).unwrap();
    let key = UuidText::parse("01890000-0000-7000-8000-000000000002").unwrap();
    Admitted::check(&Call::new(Principal::staff(cell, signed), until).with_key(key)).unwrap()
}

pub(crate) async fn begin_recovery<P: PinApi<Store = NoStore>>(
    world: &World<P>,
    admitted: &Admitted<op::StartRecovery>,
    request: StartRecoveryRequest,
) -> Result<IdentityRecovery, Halt<E>> {
    let mut context = world.context();
    let done = world
        .sign_in
        .start_recovery(&mut context, admitted, request)
        .await;
    done.map(|answer| answer.recovery)
}

pub(crate) async fn by_person<P: PinApi<Store = NoStore>>(
    world: &World<P>,
    case: Case,
    session: SessionId,
) -> Result<IdentityRecovery, Halt<E>> {
    begin_recovery(world, &public(), start(case, session)).await
}

pub(crate) async fn by_staff<P: PinApi<Store = NoStore>>(
    world: &World<P>,
    case: Case,
) -> Result<IdentityRecovery, Halt<E>> {
    let request = StartRecoveryRequest {
        case,
        session_id: None,
        party_id: Some(PartyId::parse(PARTY).unwrap()),
        new_phone: None,
    };
    let admitted = admitted::<op::StartRecovery>(Caller::Staff).unwrap();
    begin_recovery(world, &admitted, request).await
}

pub(crate) async fn stop<P: PinApi<Store = NoStore>>(
    world: &World<P>,
    admitted: &Admitted<op::StopRecovery>,
    approval_id: ApprovalId,
) -> Result<IdentityRecovery, Halt<E>> {
    let request = StopRecoveryRequest { approval_id };
    let mut context = world.context();
    let done = world
        .sign_in
        .stop_recovery(&mut context, admitted, request)
        .await;
    done.map(|answer| answer.recovery)
}

pub(crate) async fn look<P: PinApi<Store = NoStore>>(
    world: &World<P>,
    approval_id: ApprovalId,
) -> IdentityRecovery {
    let request = GetRecoveryRequest {
        approval_id: Some(approval_id),
        party_id: None,
    };
    let admitted = public::<op::GetRecovery>();
    let mut context = world.context();
    let done = world
        .sign_in
        .get_recovery(&mut context, &admitted, request)
        .await;
    done.unwrap().recovery
}

pub(crate) fn access_state<P: PinApi<Store = NoStore>>(world: &World<P>) -> String {
    world.db.ask(&format!(
        "SELECT state || ' ' || coalesce(blocked_by, '-') FROM identity.access
         WHERE party_id = '{}'",
        party()
    ))
}

pub(crate) fn events<P: PinApi<Store = NoStore>>(world: &World<P>, kind: &str) -> String {
    world.db.ask(&format!(
        "SELECT count(*) FROM identity.kit_outbox WHERE kind = 'identity.{kind}.v1'"
    ))
}

// Verifies: IDN-105, IDN-100.
// Example: IDN-121/a.
#[tokio::test]
async fn a_start_tells_a_stranger_nothing_about_any_person() {
    let world = World::new().await;
    let _phone = trusted(&world);
    let mut answers = Vec::new();
    for number in [NUMBER, UNKNOWN_NUMBER] {
        let (session, _) = start_by_number(&world, number).await;
        let found = by_person(&world, Case::LostPhone, session).await.unwrap();
        // A repeat of the start is the same recovery, another case is refused.
        let again = by_person(&world, Case::LostPhone, session).await.unwrap();
        assert_eq!(again.approval_id, found.approval_id);
        let other = by_person(&world, Case::BlockedAccess, session).await;
        assert!(matches!(other, Err(Halt::Module(E::RecoveryOpen { .. }))));
        answers.push(found);
    }
    for answer in &answers {
        assert_eq!(answer.state, State::Proving);
        // No phone waits, so there is nothing to sign: it names the recovery.
        let named = crate::phone::base64(answer.approval_id.to_string().as_bytes());
        assert_eq!(answer.content.as_str(), named);
        assert!(answer.proofs.is_empty() && !answer.started_by_staff);
    }
    let ways = |at: usize| -> Vec<Vec<IdentityProofKind>> {
        answers[at]
            .sets
            .iter()
            .map(|set| set.missing.clone())
            .collect()
    };
    assert_eq!(ways(0), ways(1));
    assert_eq!(
        ways(0).len(),
        2,
        "no set of an agent while only staff confirm"
    );
    assert_eq!(
        world
            .answers
            .lookups
            .load(std::sync::atomic::Ordering::SeqCst),
        0
    );
    let named = "SELECT count(*) FROM identity.recovery WHERE party_id IS NOT NULL";
    assert_eq!(world.db.ask(named), "0");
}

#[tokio::test]
async fn a_case_that_has_no_way_is_refused() {
    let world = World::new().await;
    let _phone = trusted(&world);
    let (by_number, _) = start_by_number(&world, NUMBER).await;
    let (on_phone, _) = begin(&world).await;
    for (case, session) in [(Case::ForgottenPin, by_number), (Case::LostPhone, on_phone)] {
        let refused = by_person(&world, case, session).await;
        assert!(matches!(refused, Err(Halt::Module(E::RecoveryNotPossible))));
    }
    // Staff cannot start what would give a new phone.
    let lost = by_staff(&world, Case::LostPhone).await;
    assert!(matches!(lost, Err(Halt::Module(E::RecoveryNotPossible))));
    // A made-up sign-in starts nothing.
    let none = SessionId::parse("ses_01m8qedc00e00800000000000z").unwrap();
    let gone = by_person(&world, Case::LostPhone, none).await;
    assert!(matches!(gone, Err(Halt::Module(E::SignInFailed))));
    assert_eq!(world.db.ask("SELECT count(*) FROM identity.recovery"), "0");
}

// Verifies: IDN-100, IDN-105, IDN-107.
// Example: IDN-107/a.
#[tokio::test]
async fn a_start_by_staff_counts_as_no_proof_and_the_person_is_told() {
    let world = World::new().await;
    let _phone = trusted(&world);
    let found = by_staff(&world, Case::ForgottenPin).await.unwrap();
    assert_eq!(found.state, State::Proving);
    assert!(found.started_by_staff);
    let ways: Vec<_> = found.sets.iter().map(|set| set.missing.clone()).collect();
    assert_eq!(ways, vec![vec![IdentityProofKind::Branch]]);
    assert_eq!(events(&world, "recoveryStarted"), "1");
    let again = by_staff(&world, Case::ForgottenPin).await;
    let Err(Halt::Module(E::RecoveryOpen { recovery_id, .. })) = again else {
        panic!("{again:?}");
    };
    assert_eq!(recovery_id, found.approval_id);
    assert_eq!(world.db.ask("SELECT count(*) FROM identity.recovery"), "1");
}

// Verifies: IDN-101.
#[tokio::test]
async fn a_stop_before_any_waiting_time_ends_only_the_recovery() {
    let world = World::new().await;
    let _phone = trusted(&world);
    let found = by_staff(&world, Case::ForgottenPin).await.unwrap();
    let id = found.approval_id;
    let admitted = public::<op::StopRecovery>();
    for _ in 0..2 {
        let stopped = stop(&world, &admitted, id).await.unwrap();
        assert_eq!(stopped.state, State::Stopped);
        assert_eq!(stopped.end_reason.unwrap().as_str(), "person");
    }
    assert_eq!(access_state(&world), "open -");
    assert_eq!(events(&world, "recoveryStopped"), "1");
    // One that has ended is free for the next.
    by_staff(&world, Case::ForgottenPin).await.unwrap();
}

/// A recovery of the person as the role of the module writes it.
pub(crate) fn written<P: PinApi<Store = NoStore>>(
    world: &World<P>,
    id: &str,
    case: &str,
    life: &str,
) -> Result<String, String> {
    attempt(
        world,
        &format!(
            "INSERT INTO identity.recovery (id, kind, party_id, expires_at)
             VALUES ('{id}', '{case}', '{}', now() + interval '{life}')",
            party()
        ),
    )
}

pub(crate) fn branch(id: &str) -> String {
    format!(
        "INSERT INTO identity.recovery_confirmation (recovery_id, kind, confirmer, second,
         document_kind, expires_at) VALUES ('{id}', 'branch', gen_random_uuid(),
         gen_random_uuid(), 'passport', now() + interval '30 minutes')"
    )
}

fn update(id: &str, set: &str) -> String {
    format!("UPDATE identity.recovery SET {set} WHERE id = '{id}'")
}

const RID: &str = "01900000-0000-7000-8000-0000000000a1";

// Verifies: IDN-100, IDN-105, IDN-107.
#[tokio::test]
async fn the_database_lets_no_recovery_pass_without_a_set_of_proofs() {
    let world = World::new().await;
    let _phone = trusted(&world);
    refuses(
        &world,
        &format!(
            "INSERT INTO identity.recovery (id, kind, state, party_id, expires_at)
             VALUES ('{RID}', 'forgotten_pin', 'ready', '{}', now() + interval '1 day')",
            party()
        ),
        "WC003: a recovery begins proving",
    );
    written(&world, RID, "forgotten_pin", "14 days").unwrap();
    for state in ["ready", "review"] {
        let set = format!("state = '{state}'");
        refuses(&world, &update(RID, &set), "WC003: no set of proofs");
    }
    let wait = "state = 'waiting', wait_until = now() + interval '1 day'";
    refuses(&world, &update(RID, wait), "WC003: no set of proofs");
    let mark = "completing_at = now()";
    refuses(
        &world,
        &update(RID, mark),
        "WC003: the recovery cannot be completed",
    );
    let done = "state = 'completed'";
    refuses(
        &world,
        &update(RID, done),
        "WC003: state of a recovery refused",
    );
    let over = "state = 'expired', end_reason = 'expired'";
    refuses(
        &world,
        &update(RID, over),
        "WC003: the recovery is not over",
    );
    refuses(
        &world,
        &update(RID, "expires_at = now() + interval '30 days'"),
        "WC003: a recovery is fixed",
    );
    // A second open one of the same person.
    let second = written(&world, SECOND, "lost_phone", "1 day").unwrap_err();
    assert!(
        second.contains("23505") && second.contains("recovery_open"),
        "{second}"
    );
    attempt(&world, &branch(RID)).unwrap();
    attempt(&world, &update(RID, "state = 'ready'")).unwrap();
    attempt(&world, &update(RID, mark)).unwrap();
}

// Verifies: IDN-101, IDN-105.
#[tokio::test]
async fn the_waiting_time_is_neither_short_nor_moved_and_an_objection_blocks() {
    let world = World::new().await;
    let _phone = trusted(&world);
    written(&world, RID, "lost_phone", "14 days").unwrap();
    attempt(&world, &branch(RID)).unwrap();
    let wait = |hours: u32| {
        update(
            RID,
            &format!("state = 'waiting', wait_until = now() + interval '{hours} hours'"),
        )
    };
    refuses(
        &world,
        &wait(11),
        "WC003: the waiting time is out of bounds",
    );
    refuses(
        &world,
        &wait(400),
        "WC003: the waiting time is out of bounds",
    );
    attempt(&world, &wait(24)).unwrap();
    for set in [
        "wait_until = now()",
        "wait_until = wait_until - interval '1 hour'",
        "wait_until = NULL, waiting_since = NULL",
        "waiting_since = now() - interval '2 days'",
    ] {
        refuses(
            &world,
            &update(RID, set),
            "WC003: the waiting time is fixed",
        );
    }
    refuses(
        &world,
        &update(RID, "state = 'ready'"),
        "WC003: no set of proofs",
    );
    refuses(
        &world,
        &update(RID, "completing_at = now()"),
        "WC003: the recovery cannot be completed",
    );
    refuses(
        &world,
        &update(RID, "state = 'proving'"),
        "WC003: state of a recovery refused",
    );

    // The objection of the person, at any moment before the end.
    let id = ApprovalId::from_bytes(uuid_bytes(RID)).unwrap();
    let stopped = stop(&world, &public(), id).await.unwrap();
    assert_eq!(stopped.state, State::Stopped);
    assert_eq!(access_state(&world), "blocked customer");
    refuses(
        &world,
        &update(RID, "state = 'ready', end_reason = NULL"),
        "WC003: a recovery that ended is fixed",
    );
    let next = written(&world, SECOND, "lost_phone", "1 day").unwrap_err();
    assert!(
        next.contains("WC003: access does not fit the case"),
        "{next}"
    );
}

pub(crate) fn uuid_bytes(text: &str) -> [u8; 16] {
    let hex: Vec<u8> = text.bytes().filter(|b| *b != b'-').collect();
    core::array::from_fn(|at| {
        let pair = core::str::from_utf8(&hex[at * 2..at * 2 + 2]).unwrap();
        u8::from_str_radix(pair, 16).unwrap()
    })
}

// Verifies: IDN-105.
#[tokio::test]
async fn an_overdue_recovery_changes_nothing_and_makes_room() {
    let world = World::new().await;
    let _phone = trusted(&world);
    written(&world, RID, "forgotten_pin", "1 millisecond").unwrap();
    refuses(&world, &branch(RID), "WC003: no recovery waits for this");
    let ready = update(RID, "state = 'ready'");
    refuses(&world, &ready, "WC003: the recovery is over");
    let shown = look(&world, ApprovalId::from_bytes(uuid_bytes(RID)).unwrap()).await;
    assert_eq!(shown.state, State::Expired);
    // The next start of the person finds room and the old one is ended.
    by_staff(&world, Case::ForgottenPin).await.unwrap();
    let states = "SELECT string_agg(state, ' ' ORDER BY created_at) FROM identity.recovery";
    assert_eq!(world.db.ask(states), "expired proving");
}

// Verifies: IDN-101.
#[tokio::test]
async fn a_block_of_the_access_stops_the_recovery() {
    let world = World::new().await;
    let _phone = trusted(&world);
    let found = by_staff(&world, Case::ForgottenPin).await.unwrap();
    world.write(&format!(
        "UPDATE identity.access SET state = 'blocked', blocked_by = 'customer', reason = 'x'
         WHERE party_id = '{}'",
        party()
    ));
    let shown = look(&world, found.approval_id).await;
    assert_eq!(shown.state, State::Stopped);
    assert_eq!(shown.end_reason.unwrap().as_str(), "blocked");
}

async fn decide<P: PinApi<Store = NoStore>>(
    world: &World<P>,
    approval_id: ApprovalId,
    (first, second): (&str, &str),
    decision: IdentityReviewDecision,
) -> Result<(), Halt<E>> {
    let admitted = staff_two::<op::DecideRecovery>(first, second);
    let request = DecideRecoveryRequest {
        approval_id,
        decision,
    };
    let mut context = world.context();
    let done = world
        .sign_in
        .decide_recovery(&mut context, &admitted, request)
        .await;
    done.map(drop)
}

/// A recovery of a person whom staff had blocked, with its confirmation, in review.
fn in_review<P: PinApi<Store = NoStore>>(world: &World<P>) -> ApprovalId {
    world.write(&format!(
        "UPDATE identity.access SET state = 'blocked', blocked_by = 'staff', reason = 'x'
         WHERE party_id = '{}'",
        party()
    ));
    written(world, RID, "blocked_access", "14 days").unwrap();
    let confirmed =
        branch(RID).replacen("gen_random_uuid()", &format!("'{}'", staff_uuid(STAFF)), 1);
    attempt(world, &confirmed).unwrap();
    let ready = update(RID, "state = 'ready'");
    refuses(world, &ready, "WC003: two members of staff must allow it");
    attempt(world, &update(RID, "state = 'review'")).unwrap();
    refuses(world, &ready, "WC003: two members of staff must allow it");
    ApprovalId::from_bytes(uuid_bytes(RID)).unwrap()
}

fn staff_uuid(id: &str) -> String {
    let bytes = StaffId::parse(id).unwrap().to_bytes();
    crate::world::hex(&bytes)
}

const THIRD: &str = "stf_01jv000000e00800000000000m";
const FOURTH: &str = "stf_01jv000000e00800000000000n";

// Verifies: IDN-102.
#[tokio::test]
async fn two_others_decide_what_staff_had_blocked() {
    let world = World::new().await;
    let _phone = trusted(&world);
    let id = in_review(&world);
    let allow = IdentityReviewDecision::Allow;
    for pair in [(STAFF, THIRD), (THIRD, STAFF)] {
        let same = decide(&world, id, pair, allow).await;
        assert!(matches!(same, Err(Halt::Module(E::SamePerson))), "{same:?}");
    }
    // The database says the same to whoever writes.
    refuses(
        &world,
        &format!(
            "INSERT INTO identity.recovery_review (recovery_id, decider, second, allowed)
             VALUES ('{RID}', '{}', gen_random_uuid(), true)",
            staff_uuid(STAFF)
        ),
        "WC003: who started or confirmed does not decide",
    );
    refuses(
        &world,
        &format!(
            "INSERT INTO identity.recovery_review (recovery_id, decider, second, allowed)
             VALUES ('{RID}', '{SECOND}', '{SECOND}', true)"
        ),
        "23514",
    );
    // Without a clear answer of risk nothing moves.
    *world.answers.risk.lock().unwrap() = None;
    let silent = decide(&world, id, (THIRD, FOURTH), allow).await;
    assert!(silent.is_err());
    assert_eq!(look(&world, id).await.state, State::Review);
    *world.answers.risk.lock().unwrap() = Some(true);
    decide(&world, id, (THIRD, FOURTH), allow).await.unwrap();
    assert_eq!(look(&world, id).await.state, State::Ready);
    let again = decide(&world, id, (THIRD, OTHER_STAFF), allow).await;
    assert!(matches!(again, Err(Halt::Module(E::RecoveryNotPossible))));
}

// Verifies: IDN-102.
#[tokio::test]
async fn a_refusal_of_staff_is_final() {
    let world = World::new().await;
    let _phone = trusted(&world);
    let id = in_review(&world);
    let refuse = IdentityReviewDecision::Refuse;
    decide(&world, id, (THIRD, FOURTH), refuse).await.unwrap();
    let shown = look(&world, id).await;
    assert_eq!(shown.state, State::Refused);
    assert_eq!(shown.end_reason.unwrap().as_str(), "review");
}
