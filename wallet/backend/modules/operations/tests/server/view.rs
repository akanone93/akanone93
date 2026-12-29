// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Customer views: a reason, the closed records, the lifetime and the limit of reveals.

use kit_contract::shared::queue::QueuePriority;
use kit_contract::{Code, Halt, Module};
use kit_ids::PartyId;
use operations::{
    GetCustomerSectionRequest, OpenCustomerRequest, OpenCustomerResponse, OpsApi, OpsError,
    OpsSection, OpsViewReason, RevealValueRequest, op,
};

use crate::queue::{put, write_as_the_module};
use crate::world::{ME, OTHER, PARTY, World, staff};

const RIGHT: &str = "wallet.ops.view";

pub(crate) async fn open(
    world: &World,
    person: &str,
    reason: OpsViewReason,
    subject: Option<&str>,
) -> Result<OpenCustomerResponse, Halt<OpsError>> {
    let request = OpenCustomerRequest {
        party_id: PartyId::parse(PARTY).unwrap(),
        reason,
        subject_id: subject.map(|s| Code::parse(s).unwrap()),
    };
    let admitted = staff::<op::OpenCustomer>(person, &[RIGHT]);
    let mut context = world.context();
    let module = &world.module;
    module.open_customer(&mut context, &admitted, request).await
}

fn code<T: core::fmt::Debug>(found: Result<T, Halt<OpsError>>) -> String {
    format!("{:?}", found.unwrap_err())
}

async fn section(world: &World, person: &str, opened: &OpenCustomerResponse) -> Option<String> {
    let request = GetCustomerSectionRequest {
        view_id: opened.view.view_id.clone(),
        section: OpsSection::Overview,
        reason: Code::parse("call").unwrap(),
    };
    let admitted = staff::<op::GetCustomerSection>(person, &[RIGHT]);
    let mut context = world.context();
    let module = &world.module;
    let found = module
        .get_customer_section(&mut context, &admitted, request)
        .await;
    found.err().map(|e| format!("{e:?}"))
}

// Verifies: OPS-013.
// Example: OPS-013/a.
#[tokio::test]
async fn a_case_needs_an_open_item_of_this_party() {
    let world = World::new().await;
    assert!(put(&world, Module::Risk, "other", QueuePriority::Normal, false).await);
    assert!(put(&world, Module::Risk, "mine", QueuePriority::Normal, true).await);
    for subject in [None, Some("other"), Some("none")] {
        let refused = open(&world, ME, OpsViewReason::Case, subject).await;
        assert!(code(refused).contains("WLT-2505"));
    }
    let audited = "SELECT count(*) FROM operations.audit WHERE result = 'WLT-2505'";
    assert_eq!(world.db.ask(audited), "3");
    assert!(
        open(&world, ME, OpsViewReason::Case, Some("mine"))
            .await
            .is_ok()
    );
}

// Verifies: OPS-017, OPS-018.
// Example: OPS-017/a.
#[tokio::test]
async fn the_record_of_a_relative_or_a_protected_person_stays_closed() {
    let world = World::new().await;
    *world.others.protected.lock().unwrap() = true;
    let refused = open(&world, ME, OpsViewReason::Call, None).await;
    assert!(code(refused).contains("WLT-2508"));
    *world.others.protected.lock().unwrap() = false;
    let opened = open(&world, ME, OpsViewReason::Call, None).await.unwrap();
    // The link is declared while the view is open: every later read is refused.
    let link = format!(
        "INSERT INTO operations.staff_link VALUES (gen_random_uuid(), '{ME}', '{PARTY}', \
         'relative', 'south', now() - interval '1 day', NULL)"
    );
    write_as_the_module(&world, &link).unwrap();
    let read = section(&world, ME, &opened).await.unwrap();
    assert!(read.contains("WLT-2507"));
    assert!(code(open(&world, ME, OpsViewReason::Audit, None).await).contains("WLT-2507"));
    assert!(world.others.alerts.lock().unwrap().contains(&"WLT-2507"));
}

// Verifies: OPS-014, OPS-015.
// Example: OPS-015/a.
#[tokio::test]
async fn a_view_ends_and_a_silent_source_is_not_an_empty_one() {
    let world = World::new().await;
    let opened = open(&world, ME, OpsViewReason::Call, None).await.unwrap();
    assert_eq!(section(&world, ME, &opened).await, None);
    assert!(section(&world, OTHER, &opened).await.is_some());
    *world.others.down.lock().unwrap() = true;
    assert!(section(&world, ME, &opened).await.is_some());
    *world.others.down.lock().unwrap() = false;
    let extend = "UPDATE operations.view SET expires_at = expires_at + interval '1 minute'";
    assert!(write_as_the_module(&world, extend).is_err());
    let close = "UPDATE operations.view SET closed_at = now()";
    write_as_the_module(&world, close).unwrap();
    let read = section(&world, ME, &opened).await.unwrap();
    assert!(read.contains("WLT-2506"));
}

// Verifies: OPS-016.
#[tokio::test]
async fn full_values_are_counted_and_never_kept() {
    let world = World::new().await;
    let opened = open(&world, ME, OpsViewReason::Call, None).await.unwrap();
    let mut given = 0;
    for _ in 0..3 {
        let request = RevealValueRequest {
            view_id: opened.view.view_id.clone(),
            field: Code::parse("phone").unwrap(),
            reason: Code::parse("call").unwrap(),
        };
        let admitted = staff::<op::RevealValue>(ME, &[RIGHT]);
        let mut context = world.context();
        let module = &world.module;
        let found = module.reveal_value(&mut context, &admitted, request).await;
        given += usize::from(found.is_ok());
    }
    assert_eq!(given, 2);
    let kept = "SELECT count(*) FROM operations.request WHERE answer LIKE '%251900%'";
    assert_eq!(world.db.ask(kept), "0");
}

// Verifies: OPS-019, OPS-020.
#[tokio::test]
async fn views_for_an_audit_or_a_restricted_matter_are_not_shown() {
    let world = World::new().await;
    let audit = open(&world, ME, OpsViewReason::Audit, None).await.unwrap();
    assert!(!audit.view.customer_visible);
    let call = open(&world, ME, OpsViewReason::Call, None).await.unwrap();
    assert!(call.view.customer_visible);
    let shown = "SELECT count(*) FROM operations.view WHERE shown = 'all'";
    assert_eq!(world.db.ask(shown), "1");
    let forced = "INSERT INTO operations.view VALUES (gen_random_uuid(), 'a', 'b', 'c', \
        'audit', '', now(), now() + interval '5 minutes', NULL, 'all', '')";
    assert!(write_as_the_module(&world, forced).is_err());
}
