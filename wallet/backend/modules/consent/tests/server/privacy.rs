// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Privacy requests: who may ask, one of a type, and the parts of a copy.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use consent::{ConsentApi, Outside, Storage, op};
use kit_contract::testing::{Ask, OTHER_PERSON, PERSON};
use kit_contract::{Approval, Caller, Declared, Module};
use kit_ids::{FixedClock, Instant};
use kit_jobs::{Job, Runner};
use serde_json::json;

use crate::world::{Silent, World, call, code, request};

macro_rules! start {
    ($world:expr, $party:expr, $kind:expr) => {
        call!(
            $world,
            start_privacy_request,
            op::StartPrivacyRequest,
            $world.as_(Caller::Customer),
            json!({"partyId": $party, "type": $kind, "details": "please send it"})
        )
    };
}

#[tokio::test(flavor = "multi_thread")]
async fn a_copy_is_asked_once_and_collects_only_what_each_module_owes() {
    let world = World::new().await;
    let copy = "CONSENT_REQUEST_TYPE_COPY";
    // Verifies: CNS-041.
    assert!(code(&start!(world, OTHER_PERSON, copy)).contains("WLT-1510"));

    // Verifies: CNS-040, CNS-042.
    // Example: CNS-042/a.
    let (first, second) = tokio::join!(async { start!(world, PERSON, copy) }, async {
        start!(world, PERSON, copy)
    },);
    let mut codes = [code(&first), code(&second)];
    codes.sort();
    assert!(
        codes[0].is_empty() && codes[1].contains("WLT-1505"),
        "{codes:?}"
    );
    let made = first.or(second).unwrap().request;
    let id = made.id.as_str().to_owned();
    let days = "SELECT (deadline_at - received_at) = interval '30 days' FROM consent.request";
    assert_eq!(world.db.ask(days), "t");
    // Nothing that the person wrote stands in clear.
    let clear =
        "SELECT count(*) FROM consent.request WHERE encode(details, 'escape') LIKE '%send%'";
    assert_eq!(world.db.ask(clear), "0");

    // Somebody else finds nothing.
    // Verifies: CNS-047.
    let get = <op::GetPrivacyRequest as Declared>::OPERATION;
    let other = world.by(&Ask::new(get, Caller::Customer).unwrap().another());
    let asked = request::<op::GetPrivacyRequest>(json!({"requestId": id}));
    let mut context = world.context();
    let found = world
        .module
        .get_privacy_request(&mut context, &other, asked)
        .await;
    assert!(code(&found).contains("WLT-1510"));

    let run = json!({"requestId": id, "etag": "1", "reason": "checked",
        "decision": "CONSENT_REQUEST_DECISION_RUN"});
    let ran = call!(
        world,
        decide_privacy_request,
        op::DecidePrivacyRequest,
        world.as_(Caller::Staff),
        run.clone()
    );
    assert_eq!(code(&ran), "");
    let second_try = call!(
        world,
        decide_privacy_request,
        op::DecidePrivacyRequest,
        world.as_(Caller::Staff),
        run
    );
    assert!(code(&second_try).contains("WLT-0006"));

    // A module delivers its own part and no other.
    // Verifies: CNS-046.
    let part = |module: &str, reference: &str| {
        json!({"requestId": id, "module": module, "state": "CONSENT_PART_STATE_DELIVERED",
            "partRef": reference})
    };
    let submit = <op::SubmitPart as Declared>::OPERATION;
    let as_lending = || {
        Ask::new(submit, Caller::System)
            .unwrap()
            .from_module(Module::Lending)
    };
    {
        let foreign = call!(
            world,
            submit_part,
            op::SubmitPart,
            world.by(&as_lending()),
            part("onboarding", "part-2")
        );
        assert!(code(&foreign).contains("WLT-0005"), "{}", code(&foreign));
        let own = call!(
            world,
            submit_part,
            op::SubmitPart,
            world.by(&as_lending()),
            part("lending", "part-1")
        );
        assert_eq!(code(&own), "");
        let changed = call!(
            world,
            submit_part,
            op::SubmitPart,
            world.by(&as_lending()),
            part("lending", "part-9")
        );
        assert!(code(&changed).contains("WLT-1512"));
    }
    let state = "SELECT state FROM consent.request";
    assert_eq!(world.db.ask(state), "running");
}

#[tokio::test]
async fn a_request_runs_only_for_a_proven_person_and_a_restriction_closes_the_use() {
    let world = World::new().await;
    let share = json!({"partyId": PERSON, "purpose": "CONSENT_PURPOSE_INSIGHTS",
        "textId": "insights", "textVersion": "4", "language": "en",
        "method": "CONSENT_METHOD_TICK", "proofRef": "screen-1", "scope": ["balance"]});
    let given = call!(world, give, op::Give, world.as_(Caller::Customer), share);
    assert_eq!(code(&given), "");
    let restrict = |purpose: &str| {
        json!({"partyId": PERSON, "type": "CONSENT_REQUEST_TYPE_RESTRICTION",
            "purposes": [purpose]})
    };
    let start = |value| {
        let admitted = world.as_(Caller::Customer);
        (admitted, value)
    };
    // A use by contract cannot be restricted.
    let (admitted, value) = start(restrict("CONSENT_PURPOSE_TERMS"));
    let terms = call!(
        world,
        start_privacy_request,
        op::StartPrivacyRequest,
        admitted,
        value
    );
    assert!(code(&terms).contains("WLT-0002"));
    let (admitted, value) = start(restrict("CONSENT_PURPOSE_INSIGHTS"));
    let made = call!(
        world,
        start_privacy_request,
        op::StartPrivacyRequest,
        admitted,
        value
    );
    let id = made.unwrap().request.id.as_str().to_owned();
    assert!(world.check(PERSON, "INSIGHTS", None, "balance").await);

    // Verifies: CNS-043.
    let skip = "UPDATE consent.request SET state = 'finished'";
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'consent.Give', \
         '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let role = "SET LOCAL ROLE consent_write";
    assert!(
        world
            .db
            .psql("postgres", &["BEGIN", cause, role, skip, "COMMIT"])
            .is_err()
    );

    // Verifies: CNS-049.
    let run = json!({"requestId": id, "etag": "1", "reason": "checked",
        "decision": "CONSENT_REQUEST_DECISION_RUN"});
    let done = call!(
        world,
        decide_privacy_request,
        op::DecidePrivacyRequest,
        world.as_(Caller::Staff),
        run
    );
    assert_eq!(code(&done), "");
    assert!(!world.check(PERSON, "INSIGHTS", None, "balance").await);
}

/// Runs every job that is due this much later.
async fn jobs_after(world: &World, later: Duration) {
    let database = world.db.open("consent", kit_testdb::LIMITS);
    let now = world
        .db
        .ask("SELECT (extract(epoch FROM now()) * 1000)::bigint");
    let later = i64::try_from(later.as_millis()).unwrap();
    let now = now.parse::<i64>().unwrap().saturating_add(later);
    let clock = FixedClock::new(Instant::from_unix_millis(now).unwrap());
    let outside: Arc<dyn Outside> = Arc::new(Silent);
    let jobs = world.module.jobs(&outside);
    let jobs: Vec<&dyn Job> = jobs.iter().map(AsRef::as_ref).collect();
    let runner = Runner::new(Storage, &database, &clock, &jobs);
    for _ in 0..20 {
        if runner.run_next().await.unwrap().is_none() {
            break;
        }
    }
}

/// A copy that staff have started.
async fn running_copy(world: &World) -> String {
    let made = start!(world, PERSON, "CONSENT_REQUEST_TYPE_COPY").unwrap();
    let id = made.request.id.as_str().to_owned();
    let run = json!({"requestId": id, "etag": "1", "reason": "checked",
        "decision": "CONSENT_REQUEST_DECISION_RUN"});
    let ran = call!(
        world,
        decide_privacy_request,
        op::DecidePrivacyRequest,
        world.as_(Caller::Staff),
        run
    );
    assert_eq!(code(&ran), "");
    id
}

#[tokio::test]
async fn a_copy_with_a_missing_part_waits_and_is_not_delivered() {
    let world = World::new().await;
    running_copy(&world).await;
    // Verifies: CNS-046.
    // Example: CNS-046/a.
    jobs_after(&world, Duration::from_hours(48)).await;
    let state = "SELECT state || coalesce(file_ref, '-') FROM consent.request";
    assert_eq!(world.db.ask(state), "waiting-");
    let failed = "SELECT count(*) FROM consent.part WHERE state = 'failed'";
    assert_eq!(world.db.ask(failed), "2");
}

#[tokio::test]
async fn a_copy_finishes_only_with_every_part() {
    let world = World::new().await;
    let id = running_copy(&world).await;
    let submit = <op::SubmitPart as Declared>::OPERATION;
    for (module, name) in [
        (Module::Lending, "lending"),
        (Module::Onboarding, "onboarding"),
    ] {
        jobs_after(&world, Duration::from_secs(60)).await;
        assert_eq!(world.db.ask("SELECT state FROM consent.request"), "running");
        let ask = Ask::new(submit, Caller::System)
            .unwrap()
            .from_module(module);
        let part = json!({"requestId": id, "module": name,
            "state": "CONSENT_PART_STATE_DELIVERED", "partRef": "part"});
        let done = call!(world, submit_part, op::SubmitPart, world.by(&ask), part);
        assert_eq!(code(&done), "");
    }
    // Verifies: CNS-045.
    jobs_after(&world, Duration::from_secs(60)).await;
    let state = "SELECT state || file_ref FROM consent.request";
    assert_eq!(world.db.ask(state), "finishedfile-1");
}

#[tokio::test]
async fn nothing_starts_or_runs_for_a_requester_who_is_not_proven() {
    let world = World::new().await;
    let stored = "SELECT (SELECT count(*) FROM consent.request) || '/' || \
                  (SELECT count(*) FROM consent.part) || '/' || \
                  (SELECT count(*) FROM consent.kit_outbox)";
    // Staff ask for a person whose identity nobody has checked.
    // Verifies: CNS-041, VER-005.
    world.facts.unchecked.store(true, Ordering::SeqCst);
    for party in [PERSON, OTHER_PERSON] {
        let refused = call!(
            world,
            start_privacy_request,
            op::StartPrivacyRequest,
            world.staff(&[Approval::Permission, Approval::Reason]),
            json!({"partyId": party, "type": "CONSENT_REQUEST_TYPE_COPY"})
        );
        assert!(code(&refused).contains("WLT-1504"), "{}", code(&refused));
        assert!(!format!("{refused:?}").contains(party), "{refused:?}");
        assert_eq!(world.db.ask(stored), "0/0/0");
    }

    // A request that stands does not run while the proof is missing.
    let made = start!(world, PERSON, "CONSENT_REQUEST_TYPE_COPY").unwrap();
    let id = made.request.id.as_str().to_owned();
    let before = world.db.ask(stored);
    let ran = call!(
        world,
        decide_privacy_request,
        op::DecidePrivacyRequest,
        world.as_(Caller::Staff),
        json!({"requestId": id, "etag": "1", "reason": "checked",
            "decision": "CONSENT_REQUEST_DECISION_RUN"})
    );
    assert!(code(&ran).contains("WLT-1504"), "{}", code(&ran));
    assert!(!format!("{ran:?}").contains(PERSON), "{ran:?}");
    assert_eq!(world.db.ask(stored), before);
    assert_eq!(
        world.db.ask("SELECT state FROM consent.request"),
        "received"
    );
}
