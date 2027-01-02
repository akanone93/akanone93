// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Deletion of the account (CNS-050 to 054).

use std::sync::atomic::Ordering;

use consent::{ConsentApi, op};
use kit_contract::testing::{Ask, PERSON};
use kit_contract::{Admitted, Approval, Caller, Declared};
use serde_json::{Value, json};

use crate::retention::{Store, place, publish, rules};
use crate::world::{World, call, code, partner, request};

pub(crate) async fn prepared() -> (World, Store) {
    let world = World::new().await;
    assert!(publish(&world, rules()).await);
    let store = Store::new(&world);
    (world, store)
}

fn deletion(party: &str) -> Value {
    json!({"partyId": party, "type": "CONSENT_REQUEST_TYPE_DELETION"})
}

fn approving(world: &World) -> Admitted<op::StartPrivacyRequest> {
    let ask = Ask::new(op::StartPrivacyRequest::OPERATION, Caller::Customer).unwrap();
    world.by(&ask.showing(&[Approval::Approve]))
}

/// A deletion of `PERSON`, approved and waiting.
pub(crate) async fn asked(world: &World) -> String {
    let made = call!(
        world,
        start_privacy_request,
        op::StartPrivacyRequest,
        approving(world),
        deletion(PERSON)
    );
    let made = made.unwrap().request;
    assert_eq!(format!("{:?}", made.state), "Waiting");
    made.id.as_str().to_owned()
}

pub(crate) async fn closed(world: &World) -> String {
    let admitted = world.as_::<op::ConfirmClosed>(Caller::System);
    let value = json!({"partyId": PERSON});
    code(&call!(
        world,
        confirm_closed,
        op::ConfirmClosed,
        admitted,
        value
    ))
}

async fn erase(world: &World, store: &Store) {
    let _ = world.db.ask(
        "ALTER TABLE consent.deletion DISABLE TRIGGER ALL;
            UPDATE consent.deletion SET tried_at = NULL;
            ALTER TABLE consent.deletion ENABLE TRIGGER ALL",
    );
    let mut context = world.context();
    world.module.erase(&mut context, store).await.unwrap();
}

pub(crate) fn state(world: &World) -> String {
    world.db.ask(
        "SELECT r.state || (d.certificate_id IS NOT NULL)::text
         FROM consent.request AS r JOIN consent.deletion AS d ON d.request_id = r.id",
    )
}

#[tokio::test]
async fn a_preview_names_what_is_kept_and_only_to_the_person() {
    let world = World::new().await;
    let ask = async |party: &str| {
        let admitted = world.as_::<op::PreviewDeletion>(Caller::Customer);
        let value = request::<op::PreviewDeletion>(json!({"partyId": party}));
        let mut context = world.context();
        world
            .module
            .preview_deletion(&mut context, &admitted, value)
            .await
    };
    // Without rules nothing is promised.
    assert!(code(&ask(PERSON).await).contains("RETENTION_INCOMPLETE"));
    assert!(publish(&world, rules()).await);
    // Verifies: CNS-050.
    let found = ask(PERSON).await.unwrap();
    assert_eq!(found.deleted_at_once.len(), 7);
    assert_eq!(found.kept.len(), 1);
    assert_eq!(found.kept[0].law.as_str(), "retention_rule");
    assert!(code(&ask("pty_01m8qedc00e008000000000002").await).contains("RECORD_NOT_FOUND"));
    place(&world, PERSON, &["messages"]).await;
    // Verifies: CNS-063.
    let held = ask(PERSON).await.unwrap();
    let kept: Vec<_> = held.kept.iter().map(|k| k.law.as_str()).collect();
    assert_eq!(kept, ["required_by_law", "retention_rule"]);
}

#[tokio::test]
async fn a_deletion_needs_the_approval_of_the_person_and_waits_for_the_closing() {
    let (world, store) = prepared().await;
    let session = world.as_(Caller::Customer);
    // Verifies: CNS-051.
    let refused = call!(
        world,
        start_privacy_request,
        op::StartPrivacyRequest,
        session,
        deletion(PERSON)
    );
    assert!(code(&refused).contains("WLT-0012"), "{}", code(&refused));
    let other = deletion("pty_01m8qedc00e008000000000002");
    let refused = call!(
        world,
        start_privacy_request,
        op::StartPrivacyRequest,
        approving(&world),
        other
    );
    assert!(code(&refused).contains("RECORD_NOT_FOUND"));
    asked(&world).await;
    assert_eq!(
        world.db.ask(
            "SELECT count(*) FROM consent.kit_outbox WHERE kind = 'consent.erasureStarted.v1'"
        ),
        "1"
    );
    erase(&world, &store).await;
    assert_eq!(store.asked(), Vec::<String>::new());
    assert_eq!(state(&world), "waitingfalse");
    // The report of the closing alone is not believed.
    world.facts.still_open.store(true, Ordering::SeqCst);
    assert!(closed(&world).await.contains("ILLEGAL_STATE_CHANGE"));
    for statement in [
        "INSERT INTO consent.erase_step (request_id, step, module, state) \
         SELECT request_id, 'unneeded', 'messages', 'done' FROM consent.deletion",
        "INSERT INTO consent.erase_step (request_id, step, module, state) \
         SELECT request_id, 'party', 'parties', 'done' FROM consent.deletion",
        "UPDATE consent.deletion SET certificate_id = gen_random_uuid()",
    ] {
        assert!(world.refuses(statement), "{statement}");
    }
}

#[tokio::test]
async fn a_closed_account_is_deleted_in_two_stages_and_certified() {
    let (world, store) = prepared().await;
    store.put("messages", "m", &[PERSON], 1);
    let shared = partner(PERSON, &["balance"]);
    call!(world, give, op::Give, world.as_(Caller::Customer), shared).unwrap();
    let id = asked(&world).await;
    assert_eq!(closed(&world).await, "");
    // Verifies: CNS-052.
    assert_eq!(
        world.db.ask("SELECT state FROM consent.record"),
        "withdrawn"
    );
    // Once closed, the deletion is not given up.
    let admitted = world.as_::<op::CancelPrivacyRequest>(Caller::Customer);
    let value = json!({"requestId": id});
    let refused = call!(
        world,
        cancel_privacy_request,
        op::CancelPrivacyRequest,
        admitted,
        value
    );
    assert!(code(&refused).contains("ILLEGAL_STATE_CHANGE"));
    assert!(world.refuses("UPDATE consent.request SET state = 'refused', refusal_code = 'x'"));
    // Money, a loan or a dispute stops it, and so does a hold.
    world.facts.money_open.store(true, Ordering::SeqCst);
    erase(&world, &store).await;
    world.facts.money_open.store(false, Ordering::SeqCst);
    let hold = place(&world, PERSON, &["logs"]).await;
    erase(&world, &store).await;
    assert_eq!(store.asked(), Vec::<String>::new());
    let two = world.staff::<op::LiftHold>(&[Approval::FourEyes, Approval::Reason]);
    let value = json!({"holdId": hold, "reason": "ended"});
    call!(world, lift_hold, op::LiftHold, two, value).unwrap();

    // Verifies: CNS-063. A hold on a case whose persons are not known stops it as well.
    place(&world, crate::retention::CASE, &["logs"]).await;
    erase(&world, &store).await;
    assert_eq!(store.asked(), Vec::<String>::new());
    world.facts.case_free.store(true, Ordering::SeqCst);

    // Nothing is given any more for a closed account, whoever writes.
    let again = partner(PERSON, &["balance"]);
    let refused = call!(world, give, op::Give, world.as_(Caller::Customer), again);
    assert!(code(&refused).contains("ILLEGAL_STATE_CHANGE"));
    let said = world.answer(
        "INSERT INTO consent.record (id, party_id, given_by, purpose, text_id, text_version, \
         language, method, channel, receiver, scope, given_at) \
         SELECT gen_random_uuid(), party_id, given_by, purpose, text_id, text_version, \
         language, method, channel, receiver, scope, given_at FROM consent.record",
    );
    assert!(said.contains("the account is closed"), "{said}");

    // A module that fails is asked again, and the others are not.
    *store.failing.lock().unwrap() = "messages".to_owned();
    erase(&world, &store).await;
    assert_eq!(store.asked(), Vec::<String>::new());
    assert_eq!(state(&world), "runningfalse");
    store.failing.lock().unwrap().clear();
    erase(&world, &store).await;
    assert_eq!(store.asked(), ["messages keep movements"]);
    assert_eq!(state(&world), "finishedfalse");
    // Before the last period has ended nothing more happens.
    erase(&world, &store).await;
    assert_eq!(store.asked(), Vec::<String>::new());
    assert!(world.refuses(
        "INSERT INTO consent.erase_step (request_id, step, module, state) \
         SELECT request_id, 'party', 'parties', 'done' FROM consent.deletion"
    ));
    assert!(world.refuses("UPDATE consent.deletion SET due_at = now()"));

    world.by_the_owner("deletion", "UPDATE consent.deletion SET due_at = now()");
    *store.failing.lock().unwrap() = "parties".to_owned();
    // Verifies: CNS-053.
    erase(&world, &store).await;
    assert_eq!(state(&world), "finishedfalse");
    let alerts = "SELECT count(*) FROM consent.kit_jobs WHERE key LIKE 'erasure_failed:%'";
    assert_eq!(world.db.ask(alerts), "1");
    store.failing.lock().unwrap().clear();
    store.asked();
    erase(&world, &store).await;
    assert_eq!(store.asked(), ["erase"]);
    assert_eq!(state(&world), "finishedtrue");
    // Verifies: CNS-054.
    assert_eq!(
        world.db.ask(
            "SELECT (kept -> 0 ->> 'category') || (kept -> 0 ->> 'law') || \
             (kept -> 0 ->> 'until' IS NOT NULL)::text || cardinality(deleted) || \
             length(hash) FROM consent.deletion"
        ),
        "movementsretention_ruletrue732"
    );
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM consent.kit_outbox WHERE kind = 'consent.dataErased.v1'"),
        "1"
    );
    let admitted = world.as_::<op::GetPrivacyRequest>(Caller::Customer);
    let value = request::<op::GetPrivacyRequest>(json!({"requestId": id}));
    let mut context = world.context();
    let found = world
        .module
        .get_privacy_request(&mut context, &admitted, value)
        .await
        .unwrap();
    assert!(found.request.certificate_id.is_some());
}

async fn held(world: &World) -> bool {
    let admitted = world.as_::<op::CheckHold>(Caller::System);
    let request = request::<op::CheckHold>(json!({"partyId": PERSON}));
    let mut context = world.context();
    let answer = world
        .module
        .check_hold(&mut context, &admitted, request)
        .await;
    answer.unwrap().held
}

#[tokio::test]
async fn staff_delete_only_with_two_persons_and_never_under_a_hold() {
    let (world, _) = prepared().await;
    let staff = world.staff(&[Approval::Permission, Approval::Reason]);
    let mut value = deletion(PERSON);
    value["reasonCode"] = "letter".into();
    let made = call!(
        world,
        start_privacy_request,
        op::StartPrivacyRequest,
        staff,
        value
    );
    let made = made.unwrap().request;
    assert_eq!(format!("{:?}", made.state), "IdentityConfirmed");
    let run = json!({"requestId": made.id.as_str(), "etag": made.etag.as_str(),
        "decision": "CONSENT_REQUEST_DECISION_RUN", "reason": "checked"});
    let one = world.staff(&[Approval::Permission, Approval::Reason]);
    let refused = call!(
        world,
        decide_privacy_request,
        op::DecidePrivacyRequest,
        one,
        run.clone()
    );
    assert!(code(&refused).contains("WLT-0012"), "{}", code(&refused));
    // Verifies: SUP-086, CNS-063.
    assert!(!held(&world).await);
    let hold = place(&world, PERSON, &["logs"]).await;
    assert!(held(&world).await);
    let two = world.staff(&[Approval::FourEyes, Approval::Reason]);
    let refused = call!(
        world,
        decide_privacy_request,
        op::DecidePrivacyRequest,
        two,
        run.clone()
    );
    assert!(code(&refused).contains("HOLD_ACTIVE"), "{}", code(&refused));
    let lifting = world.staff::<op::LiftHold>(&[Approval::FourEyes, Approval::Reason]);
    let value = json!({"holdId": hold, "reason": "ended"});
    call!(world, lift_hold, op::LiftHold, lifting, value).unwrap();
    assert!(!held(&world).await);
    for kind in ["consent.holdPlaced.v1", "consent.holdLifted.v1"] {
        let query = format!("SELECT count(*) FROM consent.kit_outbox WHERE kind = '{kind}'");
        assert_eq!(world.db.ask(&query), "1", "{kind}");
    }
    let two = world.staff(&[Approval::FourEyes, Approval::Reason]);
    let ran = call!(
        world,
        decide_privacy_request,
        op::DecidePrivacyRequest,
        two,
        run
    );
    assert_eq!(format!("{:?}", ran.unwrap().request.state), "Waiting");
}
