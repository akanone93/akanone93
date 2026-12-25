// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What complaints give other parts: queue items, many cases at once, deletion and closure.

use kit_contract::Caller;
use kit_contract::shared::closure::{self, ClosureParticipant};
use kit_contract::testing::admitted;
use kit_ids::{Instant, PartyId};
use serde_json::json;
use support::{Deadline, SupportApi, op};

use crate::calls::not_found;
use crate::world::{CLERK, CUSTOMER, PERSON, World, admit, cnv, cnv_uuid, code, request};

fn later() -> Instant {
    Instant::parse("2099-01-01T00:00:00.000Z").unwrap()
}

// Verifies: SUP-085.
#[tokio::test]
async fn an_item_of_the_queue_carries_kind_subject_priority_date_and_reason() {
    let world = World::new().await;
    let id = world.complaint().await;
    world.age(0, 240);
    world.sweep().await;
    let item = world.stub.state().items[0].clone();
    assert_eq!(item.kind.code(), "complaints");
    assert_eq!(item.subject_id.as_str(), id.to_string());
    assert_eq!(item.priority.code(), "normal");
    assert_eq!(item.reason_code, code("complaint_received"));
    let due = world.column("to_char(due AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24')");
    let deadline = item.deadline_at.unwrap().to_string();
    assert_eq!(deadline.get(..13), Some(due.as_str()));
}

// Verifies: SUP-090.
#[tokio::test]
async fn many_complaints_are_all_taken_and_share_one_item() {
    let world = World::new().await;
    {
        let mut state = world.stub.state();
        state.settings.case_rate = 2;
        for name in ["cards", "loans"] {
            state.settings.complaint_deadlines.push(Deadline {
                category: code(name),
                days: 10,
                business_days: true,
            });
        }
    }
    for (key, category) in (1..).zip(["fees", "service", "cards", "loans"]) {
        let made = world.complain(CUSTOMER, key, category, "text");
        made.await.unwrap();
    }
    world.age(0, 240);
    world.sweep().await;
    let queued = world.stub.state().queued.clone();
    let grouped = format!("rate:{PERSON}:");
    let ids: Vec<bool> = queued.iter().map(|q| q.0.starts_with(&grouped)).collect();
    assert_eq!(ids, [false, false, true, true]);
    assert_eq!(queued[2].0, queued[3].0);
}

// Verifies: SUP-086.
#[tokio::test]
async fn an_open_held_or_unpaid_case_is_not_deleted() {
    let world = World::new().await;
    let id = world.complaint().await;
    let mut context = world.context();
    let module = &world.module;
    let party = PartyId::parse(PERSON).unwrap();
    assert!(!module.delete_complaint(&mut context, id).await.unwrap());
    let due = module.retention_due(&mut context, later(), None, 10).await;
    assert_eq!(due.unwrap(), []);
    let open = module.open_cases(&mut context, party).await.unwrap();
    assert_eq!(open, [(id, None)]);
    world.withdraw(CUSTOMER, 1, id).await.unwrap();
    let due = module.retention_due(&mut context, later(), None, 10).await;
    assert_eq!(due.unwrap()[0].id, id);
    for hold in [Some(true), None] {
        world.stub.state().hold = hold;
        assert!(!module.delete_complaint(&mut context, id).await.unwrap());
    }
    world.stub.state().hold = Some(false);
    world.set(
        "compensation",
        "INSERT INTO support.compensation (complaint_id, amount, currency, asked_by, cause_id)
         SELECT id, 5, 'USD', 'stf', gen_random_uuid() FROM support.complaint",
    );
    assert!(!module.delete_complaint(&mut context, id).await.unwrap());
    world.set(
        "compensation",
        "UPDATE support.compensation SET state = 'refused'",
    );
    assert!(module.delete_complaint(&mut context, id).await.unwrap());
    assert!(module.delete_complaint(&mut context, id).await.unwrap());
    let left = "SELECT (SELECT count(*) FROM support.complaint)
        + (SELECT count(*) FROM support.case_step) + (SELECT count(*) FROM support.case_outbox)";
    assert_eq!(world.db.ask(left), "0");
}

// Verifies: SUP-086.
#[tokio::test]
async fn kept_answers_lose_their_words_with_the_case_and_a_repeat_does_nothing() {
    let world = World::new().await;
    let made = world.complain(CUSTOMER, 1, "fees", "My own words").await;
    let id = made.unwrap().complaint_id;
    world.withdraw(CUSTOMER, 2, id).await.unwrap();
    let kept = "SELECT count(*) FROM support.request WHERE answer IS NOT NULL";
    assert_eq!(world.db.ask(kept), "2");
    let mut context = world.context();
    assert!(
        world
            .module
            .delete_complaint(&mut context, id)
            .await
            .unwrap()
    );
    assert_eq!(world.db.ask(kept), "0");
    let again = world.complain(CUSTOMER, 1, "fees", "My own words").await;
    not_found(again);
    assert_eq!(world.db.ask("SELECT count(*) FROM support.complaint"), "0");
    let why = world.refusal("UPDATE support.request SET answer = NULL");
    assert!(why.contains("42501"), "{why}");
}

// Verifies: SUP-086.
#[tokio::test]
async fn kept_answers_about_a_conversation_go_with_it() {
    let world = World::new().await;
    world.conversation('1', PERSON);
    let id = cnv_uuid(&cnv('1'));
    world.set(
        "request",
        &format!(
            "INSERT INTO support.request (caller, operation, key, part, content, answer, subject,
                 cause_id)
             VALUES ('c', 'SendMessage', gen_random_uuid(), 0, sha256('a'), 'words', '{id}',
                 gen_random_uuid())"
        ),
    );
    // No part deletes a conversation yet: the guard of the kit is lifted for this one change.
    let _ = world.db.ask(&format!(
        "BEGIN;
         SELECT kit.open_cause('by-hand', sha256('a'), 'support.Test',
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL);
         ALTER TABLE support.message DISABLE TRIGGER kit_refused;
         ALTER TABLE support.conversation DISABLE TRIGGER kit_refused;
         DELETE FROM support.message WHERE conversation_id = '{id}';
         DELETE FROM support.conversation WHERE id = '{id}';
         COMMIT"
    ));
    let left = "SELECT count(*) FILTER (WHERE answer IS NULL) FROM support.request";
    assert_eq!(world.db.ask(left), "1");
}

// Verifies: SUP-086.
#[tokio::test]
async fn the_database_deletes_no_open_case() {
    let world = World::new().await;
    world.complaint().await;
    let gone = "SELECT support.delete_complaint(id) FROM support.complaint;
        SELECT 1 / (SELECT count(*) - 1 FROM support.complaint)";
    let why = world.refusal(gone);
    assert!(why.contains("22012"), "{why}");
}

// Verifies: SUP-087.
#[tokio::test]
async fn closure_lists_open_complaints_and_ends_conversations_and_notices() {
    let world = World::new().await;
    world.conversation('1', PERSON);
    let id = world.complaint().await;
    let mut context = world.context();
    let party = PartyId::parse(PERSON).unwrap();
    let ask = admitted::<closure::op::ListObligations>(Caller::System).unwrap();
    let asked = closure::ListObligationsRequest { party_id: party };
    let listed = world.module.list_obligations(&mut context, &ask, asked);
    let listed = listed.await.unwrap().obligations;
    assert_eq!(listed.len(), 1);
    assert_eq!(
        listed[0].reference.as_ref().unwrap().as_str(),
        id.to_string()
    );
    world.set(
        "service_notice",
        "INSERT INTO support.service_notice (id, services, channels, from_at, expected_until,
             cause_id)
         VALUES ('00000000-0000-4000-8000-000000000001', 'transfers', 'app', now(),
             now() + interval '1 day', gen_random_uuid())",
    );
    world.set(
        "notice_watch",
        &format!(
            "INSERT INTO support.notice_watch (notice_id, party_id, cause_id)
             VALUES ('00000000-0000-4000-8000-000000000001', '{}', gen_random_uuid())",
            crate::world::party(PERSON)
        ),
    );
    let close = closure::CloseRequest {
        party_id: party,
        closure_id: kit_ids::CaseId::parse("cas_01m8qedc00e008000000000001").unwrap(),
    };
    let ask = admitted::<closure::op::Close>(Caller::System).unwrap();
    for _ in 0..2 {
        let done = world.module.close(&mut context, &ask, close.clone());
        done.await.unwrap();
    }
    let state = "SELECT state FROM support.conversation";
    assert_eq!(world.db.ask(state), "closed");
    let untold = "SELECT count(*) FROM support.notice_watch WHERE told_at IS NULL";
    assert_eq!(world.db.ask(untold), "0");
    // The answer of the complaint is still to come: the case stays.
    assert_eq!(world.column("state"), "received");
    let admitted_read = admit::<op::GetComplaint>(CLERK, 1);
    let asked = request::<op::GetComplaint>(&json!({"complaintId": id.to_string()}));
    let read = world
        .module
        .get_complaint(&mut context, &admitted_read, asked);
    read.await.unwrap();
}
