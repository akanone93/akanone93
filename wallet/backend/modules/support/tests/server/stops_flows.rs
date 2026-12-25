// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The flows of the module, each stopped at every step boundary.

use std::collections::BTreeSet;

use kit_contract::shared::closure::{self, ClosureParticipant};
use kit_contract::testing::admitted;
use kit_contract::{Caller, Code, Token};
use kit_ids::{CaseId, DisputeId, MovementId, PartyId};
use kit_money::{Currency, Money};
use serde_json::json;
use support::{AdjustmentAnswer, DeskUpdate, Finding, op};

use crate::complaints::staff;
use crate::disputes::mov;
use crate::stops::at_every_boundary;
use crate::world::{
    CLERK, CLERK_TWO, CUSTOMER, OTHER, PERSON, Verdicts, World, party, request, write,
};

/// What the database holds, without times and random values.
const ROWS: [&str; 12] = [
    "SELECT string_agg(concat_ws(':', state, outcome, level, answer_document IS NOT NULL,
        queue_item IS NOT NULL, overdue_at IS NOT NULL, notice_sent_at IS NOT NULL,
        compensation_movement_id IS NOT NULL), ',' ORDER BY number) FROM support.complaint",
    "SELECT string_agg(concat_ws(':', kind, delivered_at IS NOT NULL), ',' ORDER BY id)
        FROM support.case_outbox",
    "SELECT string_agg(n, ',' ORDER BY n) FROM (SELECT kind || '=' || count(*) AS n
        FROM support.kit_outbox GROUP BY kind) AS e",
    "SELECT string_agg(concat_ws(':', state, assistant, assignee IS NOT NULL,
        external_ref IS NOT NULL, last_seq), ',' ORDER BY id) FROM support.conversation",
    "SELECT string_agg(concat_ws(':', seq, author), ',' ORDER BY conversation_id, seq)
        FROM support.message",
    "SELECT concat_ws('/', (SELECT string_agg(concat_ws(':', scan, told_at IS NOT NULL), ',')
        FROM support.attachment), (SELECT count(*) FROM support.part),
        (SELECT string_agg(concat_ws(':', kind, delivered_at IS NOT NULL), ',' ORDER BY id)
        FROM support.desk_entry), (SELECT count(*) FROM support.desk_update))",
    "SELECT string_agg(concat_ws(':', source, kind, state, result, queue_item IS NOT NULL,
        card_dispute_ref), ',' ORDER BY movement_id) FROM support.dispute",
    "SELECT string_agg(concat_ws(':', act, round, amount, state), ',' ORDER BY act, round)
        FROM support.dispute_money",
    "SELECT string_agg(concat_ws(':', kind, code, delivered_at IS NOT NULL), ',' ORDER BY id)
        FROM support.dispute_outbox",
    "SELECT concat_ws('/', (SELECT string_agg(concat_ws(':', amount, state), ',')
        FROM support.compensation), (SELECT string_agg(state, ',') FROM support.callback),
        (SELECT string_agg(state, ',') FROM support.service_notice),
        (SELECT string_agg((told_at IS NOT NULL)::text, ',') FROM support.notice_watch))",
    "SELECT concat_ws('/', (SELECT count(*) FROM support.call_attempt WHERE alerted_at IS NULL),
        (SELECT string_agg(count::text, ',') FROM support.search_miss))",
    "SELECT concat_ws('/', (SELECT count(*) FROM support.complaint),
        (SELECT count(*) FROM support.case_step), (SELECT count(*) FROM support.dispute))",
];

/// What the other parts were asked, each thing once: a repeat carries the same key.
fn asked(world: &World) -> String {
    let s = world.stub.state();
    let once = |all: Vec<String>| all.into_iter().collect::<BTreeSet<_>>();
    let debug = |all: &[Finding]| once(all.iter().map(|f| format!("{f:?}")).collect());
    let parts = [
        once(s.callbacks.clone()),
        once(s.over.iter().map(ToString::to_string).collect()),
        once(
            s.queued
                .iter()
                .map(|q| format!("{} {}", q.0, q.2))
                .collect(),
        ),
        once(s.withdrawn.clone()),
        once(
            s.released
                .iter()
                .map(|r| format!("{} {}", r.0, r.2))
                .collect(),
        ),
        debug(&s.told),
        once(s.desk.iter().map(|d| format!("{d:?}")).collect()),
        once(s.closed.clone()),
        once(
            s.dispute
                .notices
                .iter()
                .map(|n| format!("{} {}", n.dispute, n.code))
                .collect(),
        ),
        once(
            s.dispute
                .questions
                .iter()
                .map(|q| q.dispute.to_string())
                .collect(),
        ),
        once(
            s.dispute
                .protected
                .iter()
                .map(|p| format!("{} {}", p.dispute, p.step))
                .collect(),
        ),
        once(s.dispute.booked.keys().map(|k| format!("{k:?}")).collect()),
        once(s.adjustments.iter().map(|a| format!("{a:?}")).collect()),
    ];
    format!("{parts:?}")
}

fn end(world: &World) -> String {
    let rows: Vec<String> = ROWS.iter().map(|q| world.db.ask(q)).collect();
    format!("{}\n{}", rows.join("\n"), asked(world))
}

fn expect(reached: &BTreeSet<&'static str>, wanted: &[&str]) {
    let missed: Vec<&&str> = wanted.iter().filter(|w| !reached.contains(**w)).collect();
    assert!(
        missed.is_empty(),
        "never stopped at {missed:?}: {reached:?}"
    );
}

async fn due_work() -> World {
    let world = World::new().await;
    world.complaint().await;
    world.age(500, -1);
    let answered = world.complain(CUSTOMER, 2, "service", "Slow").await;
    let answered = answered.unwrap().complaint_id;
    world
        .decide(CLERK, 3, answered, "Sorry", "tariff")
        .await
        .unwrap();
    let notice = world.publish(4, &[("en", "Slow")]).await.unwrap();
    let id = notice.notice_id.to_string();
    let watch = request::<op::WatchNotice>(&json!({ "noticeId": id }));
    write!(world, WatchNotice, watch_notice, CUSTOMER, 5, watch).unwrap();
    let ended = request::<op::EndNotice>(&json!({ "noticeId": id }));
    write!(world, EndNotice, end_notice, CLERK, 6, ended).unwrap();
    world.publish(7, &[("en", "Still slow")]).await.unwrap();
    for (n, party_id, ends) in [(1, PERSON, "-1 hour"), (2, OTHER, "3 hours")] {
        world.set(
            "callback",
            &format!(
                "INSERT INTO support.callback (id, party_id, wanted_from, wanted_to, topic,
                     cause_id)
                 VALUES ('00000000-0000-4000-8000-00000000000{n}', '{}', now() - interval '2 hours',
                     now() + interval '{ends}', 'cards', gen_random_uuid())",
                party(party_id)
            ),
        );
    }
    world.conversation('1', PERSON);
    world.photo(8).await.unwrap();
    world.stub.state().scan = Some(Verdicts(Some(Finding::Infected)));
    world
}

// Verifies: SUP-044, SUP-046, SUP-015, SUP-034, SUP-080, VER-050.
#[tokio::test]
async fn the_sweep_and_the_scan_stopped_anywhere_end_the_same() {
    let work = async |world: &World| {
        let mut context = world.context();
        world.module.scan_next(&mut context).await.unwrap();
        world.module.sweep(&mut context).await.unwrap();
        world.module.sweep(&mut context).await.unwrap();
    };
    let reached = Box::pin(at_every_boundary(due_work, work, end)).await;
    expect(
        &reached,
        &[
            "scan_one 1",
            "scan_one 2",
            "scan_one 3",
            "scan_one 4",
            "sweep_all 1",
            "tell_rejected 1",
            "tell_rejected 2",
            "pass_time 1",
            "alert_cases 1",
            "alert_cases 4",
            "hand_over_cases 1",
            "hand_one 1",
            "hand_one 3",
            "sweep_calls 1",
            "queue_callbacks 1",
            "sweep_notices 1",
            "sweep_notices 2",
        ],
    );
}

async fn desk_work() -> World {
    let world = World::new().await;
    world.stub.state().settings.external_desk = true;
    let started = world.start(CUSTOMER, 1, "first").await.unwrap();
    let id = started.conversation.conversation_id.to_string();
    world.send(CUSTOMER, 2, &id, "second").await.unwrap();
    world
}

// Verifies: SUP-020, SUP-021, VER-050.
#[tokio::test]
async fn the_desk_stopped_anywhere_gets_each_message_and_applies_each_update_once() {
    let work = async |world: &World| {
        let mut context = world.context();
        while world.module.deliver_next(&mut context).await.unwrap() {}
        let id = world
            .db
            .ask("SELECT external_ref FROM support.conversation");
        let update = DeskUpdate {
            ticket: &id,
            update: "one",
            position: 1,
            closed: true,
            text: Some("Done"),
        };
        world
            .module
            .ticket_updated(&mut context, update)
            .await
            .unwrap();
        while world.module.deliver_next(&mut context).await.unwrap() {}
    };
    let reached = Box::pin(at_every_boundary(desk_work, work, end)).await;
    expect(
        &reached,
        &["deliver_one 1", "deliver_one 4", "send 2", "apply 1"],
    );
}

async fn dispute_work() -> World {
    let world = World::new().await;
    world.open(CUSTOMER, 1, 1, "not_me").await.unwrap();
    world.open(CUSTOMER, 2, 3, "twice").await.unwrap();
    world
}

// Verifies: SUP-062, SUP-066, SUP-091, VER-050.
#[tokio::test]
async fn the_dispute_sweep_stopped_anywhere_asks_and_books_once() {
    let work = async |world: &World| {
        let mut context = world.context();
        for _ in 0..3 {
            world.module.dispute_sweep(&mut context).await.unwrap();
        }
    };
    let reached = Box::pin(at_every_boundary(dispute_work, work, end)).await;
    expect(
        &reached,
        &[
            "collect_evidence 1",
            "watch_credits 1",
            "watch_credits 2",
            "watch_dates 1",
            "close_disputes 1",
            "move_money 1",
            "keep_money_answer 2",
            "deliver_disputes 1",
            "deliver_entry 1",
            "mark_tried 1",
        ],
    );
}

fn first_dispute(world: &World) -> DisputeId {
    let hex = world
        .db
        .ask("SELECT replace(id::text, '-', '') FROM support.dispute ORDER BY movement_id LIMIT 1");
    let number = u128::from_str_radix(hex.trim(), 16).unwrap();
    DisputeId::from_bytes(number.to_be_bytes()).unwrap()
}

// Verifies: SUP-048, SUP-065, VER-050.
#[tokio::test]
async fn money_that_staff_ask_for_is_booked_once_wherever_it_stops() {
    let prepare = async || {
        let world = World::new().await;
        world.stub.state().settings.compensation_max =
            Some(Money::new(Currency::parse("USD").unwrap(), 500));
        world.answered().await;
        world.stub.state().adjustment = Some(AdjustmentAnswer::Approved {
            movement: MovementId::parse("mov_01m8qedc00e008000000000009").unwrap(),
            approved_by: staff(CLERK_TWO),
        });
        world.open(CUSTOMER, 1, 1, "not_me").await.unwrap();
        world.set(
            "dispute",
            "UPDATE support.dispute SET credit_ask_at = NULL, credit_due_at = NULL",
        );
        world
    };
    let work = async |world: &World| {
        let complaint = world
            .db
            .ask("SELECT replace(id::text, '-', '') FROM support.complaint");
        let number = u128::from_str_radix(complaint.trim(), 16).unwrap();
        let complaint = kit_ids::ComplaintId::from_bytes(number.to_be_bytes()).unwrap();
        world
            .compensate_keyed(complaint, CLERK, 500, 60)
            .await
            .unwrap();
        let dispute = first_dispute(world);
        world.book_keyed(CLERK, dispute, 5000, 61).await.unwrap();
    };
    let records = |world: &World| {
        let kinds = world
            .db
            .ask("SELECT string_agg(ability, ',' ORDER BY ability) FROM support.ability_record");
        assert_eq!(
            kinds, "book_credit,compensate",
            "one record of each signed act"
        );
        end(world)
    };
    let reached = Box::pin(at_every_boundary(prepare, work, records)).await;
    expect(
        &reached,
        &[
            "ask_owner 1",
            "follow 1",
            "follow 3",
            "provisional_credit 1",
            "sign_compensation 1",
            "sign_credit 1",
            "answered_once 1",
        ],
    );
}

// Verifies: SUP-071, SUP-072, SUP-074, VER-050.
#[tokio::test]
async fn events_of_other_parts_open_and_close_once_wherever_they_stop() {
    let work = async |world: &World| {
        let mut context = world.context();
        let module = &world.module;
        module.money_taken(&mut context, mov(1)).await.unwrap();
        module.token_missing(&mut context, mov(2)).await.unwrap();
        module.token_ready(&mut context, mov(2)).await.unwrap();
        let card = Token::parse("card-1").unwrap();
        let kind = Code::parse("not_received").unwrap();
        module
            .card_dispute_raised(&mut context, &card, mov(3), &kind)
            .await
            .unwrap();
        let state = Code::parse("won").unwrap();
        module
            .card_dispute_changed(&mut context, &card, &state)
            .await
            .unwrap();
        module
            .movement_completed(&mut context, mov(1))
            .await
            .unwrap();
    };
    let reached = Box::pin(at_every_boundary(World::new, work, end)).await;
    expect(
        &reached,
        &[
            "open_by_event 1",
            "token_ready 1",
            "card_dispute_changed 1",
            "movement_completed 1",
        ],
    );
}

// Verifies: SUP-086, VER-050.
#[tokio::test]
async fn deletion_and_closure_stopped_anywhere_are_whole_after_the_repeat() {
    let prepare = async || {
        let world = World::new().await;
        let id = world.complaint().await;
        world.withdraw(CUSTOMER, 1, id).await.unwrap();
        world.open(CUSTOMER, 2, 1, "not_me").await.unwrap();
        let dispute = first_dispute(&world).to_string();
        let asked = request::<op::WithdrawDispute>(&json!({ "disputeId": dispute }));
        write!(world, WithdrawDispute, withdraw_dispute, CUSTOMER, 3, asked).unwrap();
        world
    };
    let work = async |world: &World| {
        let mut context = world.context();
        world.module.dispute_sweep(&mut context).await.unwrap();
        world.module.sweep(&mut context).await.unwrap();
        let party = PartyId::parse(PERSON).unwrap();
        let close = closure::CloseRequest {
            party_id: party,
            closure_id: CaseId::parse("cas_01m8qedc00e008000000000001").unwrap(),
        };
        let ask = admitted::<closure::op::Close>(Caller::System).unwrap();
        world.module.close(&mut context, &ask, close).await.unwrap();
        let owner = "SELECT replace(id::text, '-', '') FROM support.complaint";
        let found = world.db.ask(owner);
        if let Ok(number) = u128::from_str_radix(found.trim(), 16) {
            let id = kit_ids::ComplaintId::from_bytes(number.to_be_bytes()).unwrap();
            world
                .module
                .delete_complaint(&mut context, id)
                .await
                .unwrap();
        }
        if !world.db.ask("SELECT id FROM support.dispute").is_empty() {
            let id = first_dispute(world);
            world.module.delete_dispute(&mut context, id).await.unwrap();
        }
    };
    let reached = Box::pin(at_every_boundary(prepare, work, end)).await;
    expect(
        &reached,
        &["close_party 1", "delete_complaint 1", "delete_dispute 1"],
    );
}

// Verifies: SUP-025, SUP-027, VER-050.
#[tokio::test]
async fn an_assistant_that_is_stopped_never_leaves_a_conversation_without_anybody() {
    for nth in 1.. {
        let world = World::new().await;
        world.stub.state().settings.assistant = true;
        world.start(CUSTOMER, 1, "Why the limit?").await.unwrap();
        world.stub.state().assistant = Some(crate::assistant::good());
        let turn = Box::pin(async {
            let _ = world.assist().await;
        });
        if !Box::pin(world.stopped_at(nth, turn)).await {
            assert!(nth > 3, "{nth}");
            break;
        }
        // Whoever took the turn is gone: after its time a person has the conversation.
        world.set(
            "conversation",
            "UPDATE support.conversation SET
                 assistant_due = assistant_due - interval '1 hour',
                 assistant_asked_at = assistant_asked_at - interval '1 hour'",
        );
        world.assist().await;
        world.module.sweep(&mut world.context()).await.unwrap();
        let held = world.db.ask(
            "SELECT (SELECT count(*) FROM support.message WHERE author = 'assistant') <= 1
                AND (state = 'waiting_customer' OR (state = 'waiting_staff' AND NOT assistant))
             FROM support.conversation",
        );
        assert_eq!(held, "t", "stopped at {nth}");
    }
}

// Verifies: SUP-031, SUP-004, VER-050.
#[tokio::test]
async fn a_call_code_checked_again_after_a_stop_proves_the_caller_once() {
    for nth in 1.. {
        let world = World::new().await;
        let code = world.start_call(1, "cards").await.unwrap();
        let code = code.call_code.as_str().to_owned();
        let work = async { drop(world.check(2, &code).await) };
        if !Box::pin(world.stopped_at(nth, work)).await {
            break;
        }
        world.check(2, &code).await.unwrap();
        world.check(2, &code).await.unwrap();
        let used = "SELECT count(*) FROM support.call WHERE used_at IS NOT NULL";
        assert_eq!(world.db.ask(used), "1", "stopped at {nth}");
        assert_eq!(
            world.db.ask("SELECT count(*) FROM support.call_attempt"),
            "0"
        );
    }
}

// Verifies: SUP-047, VER-050.
#[tokio::test]
async fn a_read_that_is_stopped_can_be_asked_again() {
    for nth in 1.. {
        let world = World::new().await;
        let complaint = world.complaint().await;
        let dispute = world.open(CUSTOMER, 1, 1, "not_me").await.unwrap();
        let work = async {
            drop(world.read_complaint(CUSTOMER, complaint).await);
            drop(world.read_dispute(CUSTOMER, dispute.dispute_id).await);
        };
        if !Box::pin(world.stopped_at(nth, work)).await {
            assert!(nth > 2, "{nth}");
            break;
        }
        world.read_complaint(CUSTOMER, complaint).await.unwrap();
        world
            .read_dispute(CUSTOMER, dispute.dispute_id)
            .await
            .unwrap();
    }
}
