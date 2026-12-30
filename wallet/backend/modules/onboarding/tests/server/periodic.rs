// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The periodic review of the data of a customer.

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Approval, Assurance, Caller, Declared as _, Wire};
use kit_flow::{Boundaries, Boundary, Watch};
use kit_ids::{BusinessDate, PartyId, StaffId};
use onboarding::{
    ApproveDataReviewRequest, GetMeasuresRequest, GetRequirementsRequest, Notice, OnboardingApi,
    ReviewRating, StartUpgradeRequest, op,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use crate::world::{
    DEVICE, FIRST_STAFF, MINE, PHONE, Phone, SECOND_STAFF, THEIRS, World, refused_with,
};

const NUMBER: &str = "1000000001";

/// A customer who has finished registration on 2026-03-02.
async fn customer(world: &World) -> PartyId {
    let id = world.applied(MINE, PHONE, NUMBER).await;
    world.pin_and_device(id).await;
    assert_eq!(world.state_of(id), "completed");
    world.party(id)
}

fn today(world: &World, date: &str) {
    let mut state = world.fake.state();
    state.pack.as_mut().unwrap().today = BusinessDate::parse(date).unwrap();
}

fn level(world: &World, party: PartyId) -> String {
    world.fake.state().levels[&party].clone()
}

fn set(world: &World, party: PartyId, level: &str) {
    world.fake.state().levels.insert(party, level.to_owned());
}

fn review(world: &World) -> String {
    world.db.ask(
        "SELECT string_agg(state || ' ' || due_on, ', ' ORDER BY state) \
         FROM onboarding.data_review",
    )
}

fn levels_told(world: &World) -> String {
    world.db.ask(
        "SELECT count(*) FROM onboarding.kit_outbox \
         WHERE kind = 'onboarding.levelReached.v1'",
    )
}

fn approvers(world: &World, first: &str, second: bool) -> Admitted<op::ApproveDataReview> {
    world.staff::<op::ApproveDataReview>(first, second)
}

async fn approve_as(
    world: &World,
    admitted: &Admitted<op::ApproveDataReview>,
    party: PartyId,
) -> Result<(), String> {
    let request = ApproveDataReviewRequest::accept(serde_json::json!({
        "partyId": party.to_string(), "reasonCode": "data_confirmed",
    }))
    .unwrap();
    let mut context = world.context();
    let done = world
        .module
        .approve_data_review(&mut context, admitted, request)
        .await;
    done.map(drop).map_err(|halt| format!("{halt:?}"))
}

/// The approval of two persons of the staff, each time under a new key.
async fn approve(world: &World, party: PartyId) -> Result<(), String> {
    let admitted = approvers(world, FIRST_STAFF, true);
    approve_as(world, &admitted, party).await
}

fn approvals(world: &World) -> String {
    world
        .db
        .ask("SELECT count(*) FROM onboarding.review_approval")
}

// Verifies: ONB-079, STF-015.
#[tokio::test]
async fn a_review_is_approved_by_two_others_with_the_right_and_recorded() {
    let world = World::new().await;
    let party = customer(&world).await;
    let one = Ask::new(op::ApproveDataReview::OPERATION, Caller::Staff)
        .unwrap()
        .showing(&[Approval::Permission, Approval::Reason]);
    assert!(Admitted::<op::ApproveDataReview>::check(&one.call().unwrap()).is_err());
    let no_reason = Ask::new(op::ApproveDataReview::OPERATION, Caller::Staff)
        .unwrap()
        .showing(&[Approval::FourEyes]);
    assert!(Admitted::<op::ApproveDataReview>::check(&no_reason.call().unwrap()).is_err());
    let signer = Ask::new(op::ApproveDataReview::OPERATION, Caller::Staff)
        .unwrap()
        .showing(&[Approval::FourEyes, Approval::Reason])
        .holding("wallet.onboarding.approve");
    let signer = Admitted::check(&world.call(signer.call().unwrap().principal().clone())).unwrap();
    refused_with(approve_as(&world, &signer, party).await, "NOT_ALLOWED");
    for staff in [FIRST_STAFF, SECOND_STAFF] {
        world.fake.state().related = vec![StaffId::parse(staff).unwrap()];
        refused_with(approve(&world, party).await, "DECISION_NOT_ALLOWED");
    }
    world.fake.state().related = Vec::new();
    assert_eq!(approvals(&world), "0");
    let admitted = approvers(&world, FIRST_STAFF, true);
    approve_as(&world, &admitted, party).await.unwrap();
    approve_as(&world, &admitted, party).await.unwrap();
    assert_eq!(approvals(&world), "1");
    let role = |statement: &str| world.denied_to_module(statement);
    role("UPDATE onboarding.review_approval SET reason_code = 'x'");
    role("DELETE FROM onboarding.review_approval");
    role(
        "INSERT INTO onboarding.review_approval \
         SELECT cause_id, id, party_id, 'stf_1', 'stf_1', 'x' FROM onboarding.data_review \
         WHERE state <> 'done'",
    );
}

// Verifies: ONB-077.
#[tokio::test]
async fn the_due_date_follows_the_rating_and_an_unknown_one_is_the_shortest() {
    let world = World::new().await;
    let party = customer(&world).await;
    assert_eq!(review(&world), "scheduled 2027-03-02");
    let mut context = world.context();
    for (rating, due) in [
        (Some(ReviewRating::Low), "2031-03-02"),
        (Some(ReviewRating::Medium), "2029-03-01"),
        (None, "2027-03-02"),
        (Some(ReviewRating::High), "2027-03-02"),
    ] {
        world.fake.state().rating = rating;
        world
            .module
            .rating_changed(&mut context, party)
            .await
            .unwrap();
        assert_eq!(review(&world), format!("scheduled {due}"), "{rating:?}");
    }
}

// Verifies: ONB-078, ONB-079. Example: ONB-079/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_missed_review_lowers_the_level_once_and_approval_restores_it() {
    let world = World::new().await;
    let party = customer(&world).await;
    set(&world, party, "level3");
    today(&world, "2027-01-30");
    world.sweep().await;
    assert!(!world.fake.state().told.contains(&Notice::ReviewDue));
    today(&world, "2027-01-31");
    world.sweep().await;
    world.sweep().await;
    let reminders = |world: &World| {
        let state = world.fake.state();
        state
            .told
            .iter()
            .filter(|n| **n == Notice::ReviewDue)
            .count()
    };
    assert_eq!(reminders(&world), 1);
    // The last day of the grace.
    today(&world, "2027-04-01");
    world.sweep().await;
    assert_eq!(level(&world, party), "level3");
    let (sets, told) = (world.fake.state().level_sets, levels_told(&world));
    today(&world, "2027-04-02");
    tokio::join!(world.sweep(), world.sweep());
    world.sweep().await;
    assert_eq!(level(&world, party), "level1");
    assert_eq!(world.fake.state().level_sets, sets + 1);
    assert_eq!(review(&world), "overdue 2027-03-02");
    assert_ne!(levels_told(&world), told);
    approve(&world, party).await.unwrap();
    assert_eq!(level(&world, party), "level3");
    assert_eq!(review(&world), "done 2027-03-02, scheduled 2028-04-01");
    set(&world, party, "level2");
    approve(&world, party).await.unwrap();
    assert_eq!(
        level(&world, party),
        "level2",
        "nothing was taken this time"
    );
}

// Verifies: ONB-079.
#[tokio::test]
async fn approval_gives_back_nothing_that_the_review_did_not_take() {
    for (before, meanwhile, after) in [
        // Another part lowered further: it stays.
        ("level3", Some("level0"), "level0"),
        // Raised by another part meanwhile: nothing to give.
        ("level2", Some("level3"), "level3"),
        // A level below the fallback is not raised by a missed review.
        ("level0", None, "level0"),
    ] {
        let world = World::new().await;
        let party = customer(&world).await;
        set(&world, party, before);
        today(&world, "2027-04-02");
        world.sweep().await;
        if let Some(level) = meanwhile {
            set(&world, party, level);
        }
        approve(&world, party).await.unwrap();
        assert_eq!(level(&world, party), after, "{before}");
    }
}

// Verifies: ONB-079.
#[tokio::test]
async fn an_unanswered_lowering_is_repeated_and_blocks_approval_and_upgrade() {
    let world = World::new().await;
    let party = customer(&world).await;
    set(&world, party, "level3");
    world.fake.state().level_down = true;
    today(&world, "2027-04-02");
    let mut context = world.context();
    assert!(world.module.sweep(&mut context).await.is_err());
    let early = approve(&world, party).await;
    refused_with(early, "CHANGED_MEANWHILE");
    set(&world, party, "level1");
    let signed_in = Phone {
        device: DEVICE,
        level: Assurance::Al3,
        party: Some(party),
    };
    let request = StartUpgradeRequest::accept(serde_json::json!({"targetLevel": "level2"}));
    let admitted = world.customer::<op::StartUpgrade>(signed_in);
    let request = request.unwrap();
    let done = context
        .transaction_boxed(kit_db::Cause::operation("onboarding.StartUpgrade"), |tx| {
            let (world, admitted, request) = (&world, &admitted, request.clone());
            Box::pin(async move {
                Ok::<_, kit_db::DbError>(world.module.start_upgrade(tx, admitted, request).await)
            })
        })
        .await
        .unwrap();
    refused_with(done.map_err(|r| format!("{r:?}")), "NOT_ALLOWED");
    set(&world, party, "level3");
    world.fake.state().level_down = false;
    world.tamper("UPDATE onboarding.data_review SET asked_at = asked_at - interval '1 hour'");
    world.sweep().await;
    assert_eq!(level(&world, party), "level1");
}

// Verifies: ONB-077, ONB-079.
#[tokio::test]
async fn the_database_holds_what_a_review_took() {
    let world = World::new().await;
    let party = customer(&world).await;
    set(&world, party, "level3");
    today(&world, "2027-04-02");
    world.sweep().await;
    let as_module = |statement: &str| {
        let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'onboarding.SubmitStep', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let role = "SET LOCAL ROLE onboarding_write";
        world
            .db
            .psql("onboarding", &["BEGIN", cause, role, statement, "COMMIT"])
            .unwrap_err()
    };
    let set = |change: &str| format!("UPDATE onboarding.data_review SET {change}");
    for (change, text) in [
        ("level_before = 'level4'", "does not change"),
        ("lowered = false", "does not change"),
        ("since = since - 1", "does not change"),
        ("state = 'scheduled'", "not drawn"),
    ] {
        let error = as_module(&set(change));
        assert!(error.contains("WC003") && error.contains(text), "{error}");
    }
    let second = format!(
        "INSERT INTO onboarding.data_review (id, party_id, since, due_on, state) \
         VALUES (gen_random_uuid(), '{party}', '2027-01-01', '2028-01-01', 'scheduled')"
    );
    assert!(as_module(&second).contains("23505"));
}

// Verifies: ONB-080.
#[tokio::test]
async fn measures_count_and_time_without_naming_anybody() {
    let world = World::new().await;
    customer(&world).await;
    let other = world.begun(THEIRS, "+999111222444").await;
    world
        .tamper("UPDATE onboarding.application SET state = 'abandoned' WHERE state = 'collecting'");
    assert_eq!(world.state_of(other), "abandoned");
    let ask = |from: &str, to: &str| {
        GetMeasuresRequest::accept(serde_json::json!({"fromDate": from, "toDate": to})).unwrap()
    };
    let admitted = world.staff::<op::GetMeasures>(FIRST_STAFF, false);
    let mut context = world.context();
    let done = world
        .module
        .get_measures(&mut context, &admitted, ask("2000-01-01", "2099-01-01"))
        .await
        .unwrap();
    let [row] = &done.measures[..] else {
        panic!("{done:?}");
    };
    assert_eq!((row.started, row.completed, row.abandoned), (2, 1, 1));
    let phone = row.steps.iter().find(|s| s.step_code.as_str() == "phone");
    assert_eq!(phone.unwrap().count, 2);
    assert!(phone.unwrap().median_duration.is_some());
    let written = done.write().to_string();
    for personal in [PHONE, NUMBER, "Register Name", "app_", "pty_"] {
        assert!(!written.contains(personal), "{personal}: {written}");
    }
    let backwards = world
        .module
        .get_measures(&mut context, &admitted, ask("2026-02-01", "2026-01-01"))
        .await;
    refused_with(backwards.map_err(|r| format!("{r:?}")), "INVALID_REQUEST");
}

async fn why(world: &World, party: PartyId) -> Option<String> {
    let signed_in = Phone {
        device: DEVICE,
        level: Assurance::Al3,
        party: Some(party),
    };
    let admitted = world.customer::<op::GetRequirements>(signed_in);
    let request = GetRequirementsRequest::accept(serde_json::json!({
        "kind": "ONBOARDING_KIND_NEW_CUSTOMER",
    }))
    .unwrap();
    let mut context = world.context();
    let answer = world
        .module
        .get_requirements(&mut context, &admitted, request)
        .await
        .unwrap();
    answer.reason_code.map(|code| code.as_str().to_owned())
}

// Verifies: ONB-078.
#[tokio::test]
async fn the_app_shows_a_due_review_until_it_is_approved() {
    let world = World::new().await;
    let party = customer(&world).await;
    assert_ne!(why(&world, party).await.as_deref(), Some("data_review"));
    for date in ["2027-01-31", "2027-05-01"] {
        today(&world, date);
        world.sweep().await;
        assert_eq!(why(&world, party).await.as_deref(), Some("data_review"));
    }
    approve(&world, party).await.unwrap();
    assert_ne!(why(&world, party).await.as_deref(), Some("data_review"));
}

/// Ends the program at this step boundary, counted from 1.
struct StopAt(AtomicU32);

impl Watch for StopAt {
    fn reached(&self, boundary: Boundary, _: &'static std::panic::Location<'static>) {
        let left = self.0.fetch_sub(1, Ordering::SeqCst);
        assert!(left != 1, "stopped before {}", boundary.step);
    }
}

// Verifies: ONB-079.
#[tokio::test(flavor = "multi_thread")]
async fn an_approval_stopped_at_any_boundary_has_one_effect_when_repeated() {
    for nth in 1..=4 {
        let world = World::new().await;
        let party = customer(&world).await;
        set(&world, party, "level3");
        today(&world, "2027-04-02");
        world.sweep().await;
        let told = levels_told(&world);
        let principal = approvers(&world, FIRST_STAFF, true).principal().clone();
        let keyed = world.call(principal);
        let admitted = Admitted::<op::ApproveDataReview>::check(&keyed).unwrap();
        let mut watched = world.module.clone();
        let watch = Arc::new(StopAt(AtomicU32::new(nth)));
        watched.watched_by(Boundaries::watched(watch));
        let request = ApproveDataReviewRequest::accept(serde_json::json!({
            "partyId": party.to_string(), "reasonCode": "data_confirmed",
        }))
        .unwrap();
        let call = Admitted::<op::ApproveDataReview>::check(&keyed).unwrap();
        let mut context = world.context();
        let mut run = tokio::task::JoinSet::new();
        run.spawn(async move {
            let done = watched.approve_data_review(&mut context, &call, request);
            done.await.map(drop).map_err(|halt| format!("{halt:?}"))
        });
        assert!(run.join_next().await.unwrap().is_err(), "no boundary {nth}");
        approve_as(&world, &admitted, party).await.unwrap();
        assert_eq!(level(&world, party), "level3", "stop {nth}");
        assert_eq!(review(&world), "done 2027-03-02, scheduled 2028-04-01");
        assert_eq!(approvals(&world), "1");
        let after: u32 = levels_told(&world).parse().unwrap();
        assert_eq!(after, told.parse::<u32>().unwrap() + 1, "stop {nth}");
    }
}
