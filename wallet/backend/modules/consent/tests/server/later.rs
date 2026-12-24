// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What goes on after a call: notices, reminders, the sweep, and the other ways of giving.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use consent::{Answer, ConsentApi, Outside, Storage, op};
use kit_contract::testing::{Ask, PERSON};
use kit_contract::{Approval, Caller, Declared};
use kit_ids::{Clock, FixedClock};
use kit_jobs::{Job, Runner};
use serde_json::{Value, json};

use crate::world::{MINOR, OUTLET, PARTNER, Silent, World, call, code, partner, request};

/// A receiver that confirms from its `confirms_at`th call on, and counts the calls.
struct Receiver {
    calls: AtomicUsize,
    confirms_at: usize,
}

impl Outside for Receiver {
    fn tell_receiver<'a>(&'a self, _: &'a str, _: &'a str) -> Answer<'a, bool> {
        let call = self.calls.fetch_add(1, Ordering::SeqCst).saturating_add(1);
        Box::pin(async move { call >= self.confirms_at })
    }
    fn build_copy<'a>(&'a self, _: &'a str, _: &'a [String]) -> Answer<'a, Option<String>> {
        Box::pin(async { None })
    }
    fn find_affected<'a>(
        &'a self,
        _: &'a [String],
        _: &'a str,
    ) -> Answer<'a, Option<Vec<kit_ids::PartyId>>> {
        Box::pin(async { None })
    }
    fn delete_file<'a>(&'a self, _: &'a str) -> Answer<'a, bool> {
        Box::pin(async { false })
    }
}

/// Runs every job that is due this much later, with the clock of the module moved too.
pub(crate) async fn jobs_at(world: &World, later: Duration, outside: Arc<dyn Outside>) {
    let database = world.db.open("consent", kit_testdb::LIMITS);
    let now = world.clock.now();
    let then = kit_db::At(now).later(later).0;
    world.clock.set(then);
    let clock = FixedClock::new(then);
    let jobs = world.module.jobs(&outside);
    let jobs: Vec<&dyn Job> = jobs.iter().map(AsRef::as_ref).collect();
    let runner = Runner::new(Storage, &database, &clock, &jobs);
    for _ in 0..30 {
        if runner.run_next().await.unwrap().is_none() {
            break;
        }
    }
    world.clock.set(now);
}

fn alerts(world: &World, what: &str) -> String {
    world.db.ask(&format!(
        "SELECT count(*) FROM consent.kit_jobs WHERE name = 'consent.StaffAlert' AND key LIKE '{what}:%'"
    ))
}

async fn withdrawn_partner(world: &World) {
    let share = partner(PERSON, &["balance"]);
    let given = call!(world, give, op::Give, world.as_(Caller::Customer), share).unwrap();
    let value = json!({"recordId": given.record.id.to_string()});
    let gone = call!(
        world,
        withdraw,
        op::Withdraw,
        world.as_(Caller::Customer),
        value
    );
    assert_eq!(code(&gone), "");
}

#[tokio::test]
async fn a_silent_receiver_is_told_again_until_the_period_ends() {
    let world = World::new().await;
    withdrawn_partner(&world).await;
    let receiver = Arc::new(Receiver {
        calls: AtomicUsize::new(0),
        confirms_at: usize::MAX,
    });
    // Verifies: CNS-022.
    // Example: CNS-022/a.
    jobs_at(&world, Duration::from_hours(1), receiver.clone()).await;
    jobs_at(&world, Duration::from_hours(30), receiver.clone()).await;
    assert!(receiver.calls.load(Ordering::SeqCst) >= 2);
    assert_eq!(alerts(&world, "receiver_silent"), "0");
    jobs_at(&world, Duration::from_hours(73), receiver.clone()).await;
    assert_eq!(alerts(&world, "receiver_silent"), "1");
    assert!(
        !world
            .check(PERSON, "PARTNER_SHARE", Some(PARTNER), "balance")
            .await
    );
}

#[tokio::test]
async fn staff_are_reminded_at_each_point_of_a_deadline() {
    let world = World::new().await;
    let value = json!({"partyId": PERSON, "type": "CONSENT_REQUEST_TYPE_CORRECTION"});
    let made = call!(
        world,
        start_privacy_request,
        op::StartPrivacyRequest,
        world.as_(Caller::Customer),
        value
    );
    assert_eq!(code(&made), "");
    // Verifies: CNS-044.
    assert_eq!(alerts(&world, "new_request"), "1");
    let day = 86_400;
    for (days, due) in [(14, "0"), (16, "1"), (25, "2"), (31, "3")] {
        let later = Duration::from_secs(u64::saturating_mul(days, day));
        jobs_at(&world, later, Arc::new(Silent)).await;
        assert_eq!(alerts(&world, "request_due"), due, "day {days}");
    }
}

#[tokio::test]
async fn the_sweep_ends_what_has_passed_and_deletes_old_files() {
    let world = World::new().await;
    let share = partner(PERSON, &["balance"]);
    let given = call!(world, give, op::Give, world.as_(Caller::Customer), share);
    assert_eq!(code(&given), "");
    let value = json!({"partyId": PERSON, "type": "CONSENT_REQUEST_TYPE_CORRECTION"});
    let made = call!(
        world,
        start_privacy_request,
        op::StartPrivacyRequest,
        world.as_(Caller::Customer),
        value
    );
    assert_eq!(code(&made), "");
    world.by_the_owner(
        "record",
        "UPDATE consent.record SET expires_at = now() - interval '1 second'",
    );
    world.by_the_owner(
        "request",
        "UPDATE consent.request SET received_at = now() - interval '15 days'",
    );
    // Verifies: CNS-012.
    assert!(
        !world
            .check(PERSON, "PARTNER_SHARE", Some(PARTNER), "balance")
            .await
    );
    let mut context = world.context();
    world.module.sweep(&mut context, &Silent).await.unwrap();
    assert_eq!(world.db.ask("SELECT state FROM consent.record"), "expired");
    // Verifies: CNS-041.
    let request = "SELECT state || refusal_code FROM consent.request";
    assert_eq!(world.db.ask(request), "refusedidentity_not_confirmed");

    world.by_the_owner(
        "request",
        "UPDATE consent.request SET state = 'finished', file_ref = 'f-1',
             file_expires_at = now() - interval '1 second'",
    );
    // Verifies: CNS-045.
    world.module.sweep(&mut context, &Silent).await.unwrap();
    let deleted = "SELECT file_deleted FROM consent.request";
    assert_eq!(world.db.ask(deleted), "t");
    let id = world.db.ask("SELECT id FROM consent.request");
    let get = request_of::<op::GetPrivacyRequest>(json!({"requestId": id}));
    let admitted = world.as_(Caller::Customer);
    let found = world
        .module
        .get_privacy_request(&mut context, &admitted, get)
        .await;
    assert!(code(&found).contains("WLT-1513"), "{}", code(&found));
}

fn request_of<O: Declared>(value: Value) -> O::Request {
    request::<O>(value)
}

fn tick(party: &str, purpose: &str) -> Value {
    let text = purpose.to_ascii_lowercase();
    json!({"partyId": party, "purpose": format!("CONSENT_PURPOSE_{purpose}"), "textId": text,
        "textVersion": "4", "language": "en", "method": "CONSENT_METHOD_TICK",
        "proofRef": "screen-1", "scope": ["balance"]})
}

#[tokio::test]
async fn an_approval_an_agent_and_a_guardian_each_need_their_proof() {
    let world = World::new().await;
    let give = <op::Give as Declared>::OPERATION;
    let approved = |purpose: &str| {
        let mut value = tick(PERSON, purpose);
        value["method"] = "CONSENT_METHOD_APPROVAL".into();
        let ask = Ask::new(give, Caller::Customer)
            .unwrap()
            .showing(&[Approval::Approve]);
        (world.by::<op::Give>(&ask), value)
    };
    // Verifies: CNS-006.
    let (admitted, value) = approved("INSIGHTS");
    let first = call!(world, give, op::Give, admitted, value);
    assert_eq!(code(&first), "");
    let (admitted, value) = approved("LOCATION");
    let again = call!(world, give, op::Give, admitted, value);
    assert!(code(&again).contains("WLT-1502"), "{}", code(&again));

    // Verifies: CNS-007.
    let helped = |proof: &str, agent: &str| {
        let mut value = tick(PERSON, "CONTACTS_MATCHING");
        value["method"] = "CONSENT_METHOD_AGENT_ASSISTED".into();
        value["agentId"] = agent.into();
        value["proofRef"] = proof.into();
        value
    };
    let wrong = helped("forged", OUTLET);
    let wrong = call!(world, give, op::Give, world.as_(Caller::Agent), wrong);
    assert!(code(&wrong).contains("WLT-1502"), "{}", code(&wrong));
    let right = helped("signed", OUTLET);
    let done = call!(world, give, op::Give, world.as_(Caller::Agent), right);
    assert_eq!(code(&done), "");

    // Verifies: CNS-073.
    let value = tick(MINOR, "MARKETING");
    let guarded = call!(world, give, op::Give, world.as_(Caller::Customer), value);
    assert_eq!(guarded.unwrap().record.given_by.to_string(), PERSON);
    assert!(world.check(MINOR, "MARKETING", None, "balance").await);
}

#[tokio::test]
async fn a_correction_needs_its_evidence() {
    let world = World::new().await;
    let value = json!({"partyId": PERSON, "type": "CONSENT_REQUEST_TYPE_CORRECTION"});
    let made = call!(
        world,
        start_privacy_request,
        op::StartPrivacyRequest,
        world.as_(Caller::Customer),
        value
    );
    let id = made.unwrap().request.id.as_str().to_owned();
    let decide = |etag: &str, decision: &str| {
        json!({"requestId": id, "etag": etag, "reason": "checked",
            "decision": format!("CONSENT_REQUEST_DECISION_{decision}")})
    };
    let value = decide("1", "RUN");
    let ran = call!(
        world,
        decide_privacy_request,
        op::DecidePrivacyRequest,
        world.as_(Caller::Staff),
        value
    );
    let etag = ran.unwrap().request.etag.as_str().to_owned();
    // Verifies: CNS-048.
    let value = decide(&etag, "CORRECT");
    let bare = call!(
        world,
        decide_privacy_request,
        op::DecidePrivacyRequest,
        world.as_(Caller::Staff),
        value.clone()
    );
    assert!(code(&bare).contains("WLT-1502"), "{}", code(&bare));
    world.facts.evidenced.store(true, Ordering::SeqCst);
    let done = call!(
        world,
        decide_privacy_request,
        op::DecidePrivacyRequest,
        world.as_(Caller::Staff),
        value
    );
    assert_eq!(code(&done), "");
}

#[tokio::test]
async fn lists_come_in_pages_and_show_only_the_own() {
    let world = World::new().await;
    for purpose in ["INSIGHTS", "LOCATION", "CONTACTS_MATCHING"] {
        let value = tick(PERSON, purpose);
        let done = call!(world, give, op::Give, world.as_(Caller::Customer), value);
        assert_eq!(code(&done), "");
    }
    let list = <op::List as Declared>::OPERATION;
    let mut context = world.context();
    let mut seen = Vec::new();
    let mut token = None;
    for _ in 0..3 {
        let mut value = json!({"partyId": PERSON, "pageSize": 2});
        if let Some(token) = &token {
            value["pageToken"] = Value::String(String::clone(token));
        }
        let ask = Ask::new(list, Caller::Customer).unwrap();
        let asked = request_of::<op::List>(value);
        let page = world
            .module
            .list(&mut context, &world.by(&ask), asked)
            .await;
        let page = page.unwrap();
        seen.extend(page.records.iter().map(|r| r.id.to_string()));
        token = page.next_page_token.map(|t| t.as_str().to_owned());
        if token.is_none() {
            break;
        }
    }
    seen.dedup();
    assert_eq!(seen.len(), 3);
    // Verifies: CNS-047.
    let other = Ask::new(list, Caller::Customer).unwrap().another();
    let asked = request_of::<op::List>(json!({"partyId": PERSON}));
    let found = world
        .module
        .list(&mut context, &world.by(&other), asked)
        .await;
    assert!(code(&found).contains("WLT-1510"));
}
