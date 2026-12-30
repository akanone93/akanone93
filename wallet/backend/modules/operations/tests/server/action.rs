// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Actions on a customer: who may, how often the owner is asked, and what goes stale.

use kit_contract::{Base64, Code, EntityRef, Halt, UuidText};
use kit_ids::StaffChangeId;
use operations::{
    ApproveActionRequest, OpsApi, OpsError, OpsViewReason, PrepareActionRequest,
    PrepareActionResponse, op,
};

use crate::view::open;
use crate::world::{CHANGE, ME, OTHER, PARTY, World, staff, twice};
use operations::{Down, PutFilterRequest, StaffOutcome};

type Prepared = Result<PrepareActionResponse, Halt<OpsError>>;

async fn prepare(world: &World, action: &str, view: &UuidText, key: u8) -> Prepared {
    let request = PrepareActionRequest {
        view_id: Some(view.clone()),
        item_id: None,
        action: Code::parse(action).unwrap(),
        subject_id: EntityRef::parse(PARTY).unwrap(),
        reason: Code::parse("asked").unwrap(),
        content: Base64::parse("e30=").unwrap(),
        idempotency: UuidText::parse(&format!("00000000-0000-4000-8000-0000000000{key:02x}"))
            .unwrap(),
    };
    let admitted = staff::<op::PrepareAction>(ME, &["wallet.ops.action.prepare"]);
    let mut context = world.context();
    let module = &world.module;
    module
        .prepare_action(&mut context, &admitted, request)
        .await
}

async fn approve(world: &World, person: &str, id: &UuidText) -> Result<bool, String> {
    let request = ApproveActionRequest {
        action_id: id.clone(),
        change_id: StaffChangeId::parse(CHANGE).unwrap(),
        reason: Code::parse("checked").unwrap(),
    };
    let admitted = twice::<op::ApproveAction>(person, &["wallet.ops.action.approve"]);
    let mut context = world.context();
    let module = &world.module;
    let done = module
        .approve_action(&mut context, &admitted, request)
        .await;
    done.map(|a| a.done).map_err(|e| format!("{e:?}"))
}

async fn view_as(world: &World, role: &'static str) -> UuidText {
    *world.others.role.lock().unwrap() = Some(role);
    let opened = open(world, ME, OpsViewReason::Call, None).await.unwrap();
    opened.view.view_id
}

// Verifies: OPS-031, OPS-035.
// Example: OPS-035/a.
#[tokio::test]
async fn a_lost_answer_is_asked_again_under_one_key_and_never_shown_as_done() {
    let world = World::new().await;
    let view = view_as(&world, "support_agent").await;
    *world.others.lost.lock().unwrap() = 4;
    let first = prepare(&world, "identity.BlockAccess", &view, 1)
        .await
        .unwrap();
    assert!(!first.done);
    let again = prepare(&world, "identity.BlockAccess", &view, 1)
        .await
        .unwrap();
    assert!(again.done);
    assert_eq!(again.action_id, first.action_id);
    let asked = world.others.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 5);
    assert!(asked.iter().all(|key| *key == asked[0]));
    assert_eq!(world.db.ask("SELECT count(*) FROM operations.action"), "1");
}

// Verifies: OPS-030, OPS-034.
#[tokio::test]
async fn only_the_role_of_the_row_prepares_and_a_refusal_is_recorded() {
    let world = World::new().await;
    let view = view_as(&world, "fraud_analyst").await;
    assert!(
        prepare(&world, "identity.BlockAccess", &view, 1)
            .await
            .is_err()
    );
    assert!(world.others.asked.lock().unwrap().is_empty());
    *world.others.refuse.lock().unwrap() = true;
    let refused = prepare(&world, "wallet.SetRestriction", &view, 2).await;
    let shown = format!("{:?}", refused.unwrap_err());
    assert!(shown.contains("WLT-0005"), "{shown}");
    let kept = "SELECT state || ' ' || refusal FROM operations.action";
    assert_eq!(world.db.ask(kept), "refused WLT-0005");
}

// Verifies: OPS-030, OPS-032.
// Example: OPS-032/a.
#[tokio::test]
async fn the_maker_never_approves_and_a_changed_subject_ends_the_change() {
    let world = World::new().await;
    let view = view_as(&world, "support_lead").await;
    let action = "pricing.GrantTemporaryLimit";
    let prepared = prepare(&world, action, &view, 1).await.unwrap();
    assert!(!prepared.done);
    let id = prepared.action_id;
    assert!(
        approve(&world, ME, &id)
            .await
            .unwrap_err()
            .contains("WLT-2511")
    );
    // The right of the second person is taken away in between.
    *world.others.role.lock().unwrap() = Some("engineer");
    assert!(approve(&world, OTHER, &id).await.is_err());
    *world.others.role.lock().unwrap() = Some("support_lead");
    "raised".clone_into(&mut world.others.state.lock().unwrap());
    assert!(
        approve(&world, OTHER, &id)
            .await
            .unwrap_err()
            .contains("WLT-2509")
    );
    assert!(
        approve(&world, OTHER, &id)
            .await
            .unwrap_err()
            .contains("WLT-2509")
    );
    assert!(world.others.asked.lock().unwrap().is_empty());
    assert!(world.others.alerts.lock().unwrap().contains(&"ended"));
}

// Verifies: OPS-032, OPS-036.
#[tokio::test]
async fn an_approved_action_is_carried_out_once_and_a_stop_needs_no_risk() {
    let world = World::new().await;
    let view = view_as(&world, "support_lead").await;
    let action = "pricing.GrantTemporaryLimit";
    let id = prepare(&world, action, &view, 1).await.unwrap().action_id;
    let (first, second) = tokio::join!(approve(&world, OTHER, &id), approve(&world, OTHER, &id));
    assert!(first == Ok(true) || second == Ok(true));
    let done = "SELECT state FROM operations.action";
    assert_eq!(world.db.ask(done), "done");
    let view = view_as(&world, "support_agent").await;
    *world.others.protected_down.lock().unwrap() = true;
    assert!(
        prepare(&world, "identity.BlockAccess", &view, 2)
            .await
            .unwrap()
            .done
    );
}

// Verifies: OPS-036, CFG-012.
#[tokio::test]
async fn on_old_settings_only_what_stops_is_carried_out() {
    let world = World::new().await;
    let view = view_as(&world, "support_agent").await;
    let (action, stop) = ("identity.StartRecovery", "identity.BlockAccess");
    *world.others.outdated.lock().unwrap() = true;
    let stopped = prepare(&world, stop, &view, 1).await.unwrap();
    assert!(stopped.done);
    let refused = prepare(&world, action, &view, 2).await.unwrap_err();
    assert!(format!("{refused:?}").contains("WLT-0010"), "{refused:?}");
    // Prepared before, it is not carried out either; nobody was asked for it.
    *world.others.outdated.lock().unwrap() = false;
    assert!(!prepare(&world, action, &view, 3).await.unwrap().done);
    *world.others.outdated.lock().unwrap() = true;
    let asked = world.others.asked.lock().unwrap().len();
    prepare(&world, action, &view, 3).await.unwrap_err();
    assert_eq!(world.others.asked.lock().unwrap().len(), asked);
    *world.others.outdated.lock().unwrap() = false;
    assert!(prepare(&world, action, &view, 3).await.unwrap().done);
}

// Verifies: RSK-100, OPS-036.
#[tokio::test]
async fn a_sensitive_action_runs_only_if_risk_allows_it_and_a_stop_asks_nothing() {
    let world = World::new().await;
    let view = view_as(&world, "support_agent").await;
    let action = "identity.StartRecovery";
    prepare(&world, action, &view, 1).await.unwrap();
    let answers = [
        Err(Down),
        Ok(StaffOutcome::Refuse),
        Ok(StaffOutcome::Hold),
        Ok(StaffOutcome::Challenge),
    ];
    for answer in answers {
        *world.others.risk.lock().unwrap() = Some(answer);
        assert!(
            prepare(&world, action, &view, 1).await.is_err(),
            "{answer:?}"
        );
        assert!(world.others.asked.lock().unwrap().is_empty(), "{answer:?}");
    }
    *world.others.risk.lock().unwrap() = Some(Err(Down));
    let stop = prepare(&world, "identity.BlockAccess", &view, 2)
        .await
        .unwrap();
    assert!(stop.done);
    *world.others.risk.lock().unwrap() = None;
    assert!(prepare(&world, action, &view, 1).await.unwrap().done);
    assert_eq!(world.others.asked.lock().unwrap().len(), 2);
}

// Verifies: OPS-111.
#[tokio::test]
async fn a_saved_filter_takes_no_number_of_a_person_and_is_seen_by_its_owner_only() {
    let world = World::new().await;
    let put = async |code: &str, key: u8| {
        // The type of a code refuses long runs of digits itself.
        let Ok(code) = Code::parse(code) else {
            return false;
        };
        let request = PutFilterRequest {
            name: Code::parse("mine").unwrap(),
            page: Code::parse("queue").unwrap(),
            codes: vec![code],
        };
        let admitted = staff::<op::PutFilter>(ME, &["wallet.ops.daily"]);
        let _ = key;
        let mut context = world.context();
        context
            .transaction_boxed(kit_db::Cause::operation("ops.Test"), |tx| {
                let (module, admitted, request) = (&world.module, &admitted, request.clone());
                Box::pin(async move {
                    let done = module.put_filter(tx, admitted, request).await;
                    Ok::<_, kit_db::DbError>(done.is_ok())
                })
            })
            .await
            .unwrap()
    };
    for personal in ["p251911234567", "acct_1000_2000", "ab_90812"] {
        assert!(!put(personal, 1).await, "{personal}");
    }
    assert_eq!(world.db.ask("SELECT count(*) FROM operations.filter"), "0");
    assert!(put("status_open_30d", 2).await);
    let mine = "SELECT count(*) FROM operations.filter WHERE NOT ended";
    assert_eq!(world.db.ask(mine), "1");
}
