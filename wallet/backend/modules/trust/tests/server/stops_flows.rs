// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The flows of the module, each stopped at every step boundary and repeated with the same key.

use std::collections::BTreeSet;

use kit_contract::UuidText;
use trust::{
    AnswerInvitationRequest, CreateStopCodeRequest, EndStopCodeRequest, KeepStopRequest,
    LiftEmergencyStopRequest, RemoveTrustedPersonRequest, ResignRequest, TrustApi,
    TrustFirstPayment, op,
};

use crate::calls::{nothing, stranger, with_code};
use crate::people::{first, scope};
use crate::stops::at_every_boundary;
use crate::world::{NUMBER, OTHER, OWNER, Who, World, person};

/// What the database holds, without times and random values.
const ROWS: [&str; 12] = [
    "SELECT string_agg(concat_ws(':', stop_state, stop_no, stop_by, lift_way, lift_risk_ok,
        lift_watch_ok), ',' ORDER BY party_id) FROM trust.protection",
    "SELECT string_agg(concat_ws(':', stop_no, step, state), ',' ORDER BY stop_no, step)
        FROM trust.stop_step",
    "SELECT concat_ws('/', (SELECT count(*) FROM trust.stop_code),
        (SELECT count(*) FROM trust.helper_try), (SELECT count(*) FROM trust.unsigned_stop))",
    "SELECT string_agg(concat_ws(':', first_payment, wait_seconds, pending_first,
        send_no = sent_no), ',') FROM trust.choice",
    "SELECT string_agg(concat_ws(':', state, ended_why, released_at IS NOT NULL), ','
        ORDER BY trusted_party_id) FROM trust.trusted_person",
    "SELECT string_agg(concat_ws(':', kind, state, result, case_id IS NOT NULL), ','
        ORDER BY number) FROM trust.fraud_report",
    "SELECT string_agg(concat_ws(':', step, state), ',' ORDER BY step, target, state)
        FROM trust.report_step",
    "SELECT concat_ws('/', (SELECT string_agg(concat_ws(':', state, amount), ',')
        FROM trust.kept_amount), (SELECT count(*) FROM trust.report_payment),
        (SELECT count(*) FROM trust.report_fact), (SELECT count(*) FROM trust.report_decision))",
    "SELECT concat_ws('/', (SELECT string_agg(concat_ws(':', answer, recorded_at IS NOT NULL),
        ',') FROM trust.warning_answer), (SELECT count(*) FROM trust.warning_told))",
    "SELECT concat_ws('/', count(*), count(answer)) FROM trust.request",
    "SELECT string_agg(n, ',' ORDER BY n) FROM (SELECT kind || '=' || count(*) AS n
        FROM trust.kit_outbox GROUP BY kind) AS e",
    "SELECT concat_ws('/', (SELECT count(*) FROM trust.proof_given),
        (SELECT count(*) FROM trust.used_approval))",
];

/// What the other parts were asked, each thing once: a repeat carries the same key.
fn asked(world: &World) -> String {
    let s = world.stub.state();
    let once = |all: Vec<String>| all.into_iter().collect::<BTreeSet<_>>();
    let parts = [
        once(s.orders.iter().map(|o| o.step.code().to_owned()).collect()),
        once(
            s.proofs
                .iter()
                .map(|p| format!("{:?} {:?}", p.0, p.1.approval))
                .collect(),
        ),
        once(
            s.protections
                .iter()
                .map(|p| format!("{:?} {:?}", p.first_payment, p.wait))
                .collect(),
        ),
        once(s.records.iter().map(|r| r.quote.to_string()).collect()),
        once(
            s.reports
                .acts
                .iter()
                .map(|a| a.action.step().to_owned())
                .collect(),
        ),
    ];
    format!("{parts:?}")
}

pub(crate) fn end(world: &World) -> String {
    let rows: Vec<String> = ROWS.iter().map(|q| world.ask(q)).collect();
    format!("{}\n{}", rows.join("\n"), asked(world))
}

pub(crate) fn expect(reached: &BTreeSet<&'static str>, wanted: &[&str]) {
    let missed: Vec<&&str> = wanted.iter().filter(|w| !reached.contains(**w)).collect();
    assert!(
        missed.is_empty(),
        "never stopped at {missed:?}: {reached:?}"
    );
}

/// The same key every time, as the repeat of a request has it.
pub(crate) fn same(n: u32) -> UuidText {
    UuidText::parse(&format!("00000000-0000-4000-9000-{n:012}")).unwrap()
}

/// One operation with the key of this number; it must be answered.
macro_rules! ask {
    ($world:expr, $op:ident, $method:ident, $who:expr, $key:expr, $request:expr) => {{
        let admitted = person::<op::$op>($who, same($key)).unwrap();
        let mut ctx = $world.context();
        let done = $world.module.$method(&mut ctx, &admitted, $request).await;
        done.map_err(|e| format!("{e:?}")).unwrap()
    }};
}

pub(crate) use ask;

pub(crate) async fn resume(world: &World) {
    let mut ctx = world.context();
    for _ in 0..2 {
        world.module.resume(&mut ctx).await.unwrap();
    }
}

async fn stop(world: &World) {
    ask!(
        world,
        SetEmergencyStop,
        set_emergency_stop,
        OWNER,
        1,
        nothing()
    );
}

async fn stopped() -> World {
    let world = World::new().await;
    stop(&world).await;
    world
}

// Verifies: TRS-011, TRS-012, VER-050.
#[tokio::test]
async fn a_stop_that_is_interrupted_anywhere_is_whole_after_the_repeat() {
    let work = async |world: &World| {
        stop(world).await;
        resume(world).await;
    };
    let reached = at_every_boundary(World::new, work, end).await;
    expect(
        &reached,
        &[
            "claim 1",
            "stop_own 1",
            "run_steps 1",
            "run_steps 2",
            "record 1",
            "finish 1",
        ],
    );
}

// Verifies: TRS-019, VER-050.
#[tokio::test]
async fn a_lift_that_is_interrupted_anywhere_frees_once() {
    let work = async |world: &World| {
        let request = LiftEmergencyStopRequest {
            party_id: None,
            face_check_id: None,
        };
        ask!(
            world,
            LiftEmergencyStop,
            lift_emergency_stop,
            OWNER.plus(1),
            2,
            request
        );
        world.pass_time();
        resume(world).await;
    };
    let reached = at_every_boundary(stopped, work, end).await;
    expect(
        &reached,
        &[
            "start 1",
            "run_lift 1",
            "run_lift 2",
            "run_lift 3",
            "run_lift 4",
        ],
    );
}

// Verifies: TRS-014, VER-050.
#[tokio::test]
async fn an_undo_that_is_interrupted_anywhere_ends_the_stop_once() {
    let work = async |world: &World| {
        let request = KeepStopRequest {
            party_id: None,
            undo: true,
        };
        ask!(world, KeepStop, keep_stop, OWNER.approving(2), 3, request);
        resume(world).await;
    };
    let reached = at_every_boundary(stopped, work, end).await;
    expect(&reached, &["claim 1", "start 1", "run_lift 3", "finish 1"]);
}

// Verifies: TRS-019, VER-050.
#[tokio::test]
async fn keeping_the_stop_ends_a_waiting_lift_once_wherever_it_stops() {
    let prepare = async || {
        let world = stopped().await;
        let request = LiftEmergencyStopRequest {
            party_id: None,
            face_check_id: None,
        };
        ask!(
            world,
            LiftEmergencyStop,
            lift_emergency_stop,
            OWNER.plus(1),
            2,
            request
        );
        world
    };
    let work = async |world: &World| {
        let request = KeepStopRequest {
            party_id: None,
            undo: false,
        };
        ask!(world, KeepStop, keep_stop, OWNER, 24, request);
        resume(world).await;
    };
    let reached = at_every_boundary(prepare, work, end).await;
    expect(&reached, &["claim 1", "keep 1", "finish 1"]);
}

// Verifies: TRS-015, VER-050.
#[tokio::test]
async fn a_stop_by_a_helper_is_set_once_wherever_it_is_interrupted() {
    let prepare = async || {
        let world = World::new().await;
        let request = CreateStopCodeRequest { language: None };
        let made = ask!(
            world,
            CreateStopCode,
            create_stop_code,
            OWNER.approving(1),
            4,
            request
        );
        let code = made.stop_code.unwrap().as_str().to_owned();
        (world, code)
    };
    let mut reached = BTreeSet::new();
    for nth in 1.. {
        let (world, code) = prepare().await;
        let work = async |world: &World| {
            let request = with_code(NUMBER, &code);
            ask!(
                world,
                SetEmergencyStop,
                set_emergency_stop,
                stranger(),
                5,
                request
            );
        };
        if !Box::pin(world.stopped_at(nth, work(&world))).await {
            break;
        }
        reached.insert(nth);
        crate::stops::time_passes(&world);
        work(&world).await;
        resume(&world).await;
        assert_eq!(world.state(), "active", "stopped at {nth}");
        let steps = world.ask("SELECT count(*) FROM trust.stop_step WHERE stop_no <> 1");
        assert_eq!(steps, "0", "stopped at {nth}");
    }
    assert!(reached.len() >= 5, "{reached:?}");
}

// Verifies: TRS-015, VER-050.
#[tokio::test]
async fn a_stop_code_is_made_and_ended_once_wherever_it_is_interrupted() {
    let work = async |world: &World| {
        let request = CreateStopCodeRequest { language: None };
        ask!(
            world,
            CreateStopCode,
            create_stop_code,
            OWNER.approving(1),
            6,
            request
        );
        let request = EndStopCodeRequest { lost: false };
        ask!(world, EndStopCode, end_stop_code, OWNER, 7, request);
    };
    let reached = at_every_boundary(World::new, work, end).await;
    expect(&reached, &["make_code 1", "end_code 1"]);
}

// Verifies: TRS-036, VER-050.
#[tokio::test]
async fn a_choice_that_is_interrupted_anywhere_reaches_the_decider_once() {
    let work = async |world: &World| {
        let off = first(TrustFirstPayment::Off, None);
        ask!(world, SetProtection, set_protection, OWNER, 8, off);
        resume(world).await;
    };
    let reached = at_every_boundary(World::new, work, end).await;
    expect(
        &reached,
        &["claim 1", "apply_choice 1", "push 1", "push 2", "push 3"],
    );
}

// Verifies: TRS-031, TRS-035, VER-050.
#[tokio::test]
async fn a_trusted_person_is_named_answers_and_resigns_once() {
    let work = async |world: &World| {
        let invited = ask!(
            world,
            InviteTrustedPerson,
            invite_trusted_person,
            OWNER.plus(1),
            9,
            scope(OTHER, 1)
        );
        let relation_id = invited.relation.relation_id;
        let trusted = Who {
            party: Some(OTHER),
            phone: Some(crate::world::PHONE_2),
            ..OWNER
        };
        let answer = AnswerInvitationRequest {
            relation_id,
            accept: true,
        };
        ask!(
            world,
            AnswerInvitation,
            answer_invitation,
            trusted.approving(2),
            10,
            answer
        );
        ask!(
            world,
            Resign,
            resign,
            trusted,
            11,
            ResignRequest { relation_id }
        );
        resume(world).await;
    };
    let reached = at_every_boundary(World::new, work, end).await;
    expect(
        &reached,
        &[
            "apply_invitation 1",
            "apply_answer 1",
            "apply_resignation 1",
        ],
    );
}

// Verifies: TRS-031, VER-050.
#[tokio::test]
async fn a_trusted_person_is_removed_and_kept_once_wherever_it_stops() {
    let work = async |world: &World| {
        let request = scope(OTHER, 1);
        let invited = ask!(
            world,
            InviteTrustedPerson,
            invite_trusted_person,
            OWNER.plus(1),
            20,
            request
        );
        let relation_id = invited.relation.relation_id;
        let trusted = Who {
            party: Some(OTHER),
            phone: Some(crate::world::PHONE_2),
            ..OWNER
        };
        let answer = AnswerInvitationRequest {
            relation_id,
            accept: true,
        };
        ask!(
            world,
            AnswerInvitation,
            answer_invitation,
            trusted.approving(2),
            23,
            answer
        );
        for (withdraw, key) in [(false, 21), (true, 22)] {
            let request = RemoveTrustedPersonRequest {
                relation_id,
                withdraw,
            };
            ask!(
                world,
                RemoveTrustedPerson,
                remove_trusted_person,
                OWNER.plus(key),
                key,
                request
            );
        }
        resume(world).await;
    };
    let reached = at_every_boundary(World::new, work, end).await;
    expect(&reached, &["apply_removal 1"]);
}
