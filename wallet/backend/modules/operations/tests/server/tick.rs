// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The own work of the module, entries of other modules and the rights of an auditor.

use kit_contract::{Admitted, Call, Code, Declared, Module, PersonalText, Principal, Signed};
use kit_ids::{AuditEntryId, CellId, FixedClock, Instant, SeededRandom, StaffId};
use operations::{ForeignEntry, OPERATIONS, Restriction};

use crate::world::{ME, World};

fn entry(action: &str) -> ForeignEntry {
    let clock = FixedClock::new(Instant::from_unix_millis(1_800_000_000_000).unwrap());
    ForeignEntry {
        id: AuditEntryId::new(&clock, &SeededRandom::new(3)),
        staff: Some(StaffId::parse(ME).unwrap()),
        party: None,
        by_customer: false,
        action: Code::parse(action).unwrap(),
        subjects: Vec::new(),
        reason: None,
        refused: None,
        restriction: Restriction::Open,
    }
}

fn module(module: Module) -> Principal {
    let cell = CellId::parse("cel_01m8qedc00e008000000000001").unwrap();
    let purpose = module.purposes().first().unwrap();
    Principal::module(cell, module, purpose).unwrap()
}

// Verifies: OPS-070, OPS-071, OPS-074.
#[tokio::test]
async fn entries_reach_the_watch_in_order_and_a_late_one_is_told() {
    let world = World::new().await;
    let mut context = world.context();
    let risk = module(Module::Risk);
    let theirs = entry("risk.Decide");
    let other = entry("ops.Seed");
    let forged = world.module.receive(&mut context, &risk, &other).await;
    assert!(forged.is_err());
    for _ in 0..2 {
        world
            .module
            .receive(&mut context, &risk, &theirs)
            .await
            .unwrap();
    }
    assert_eq!(world.db.ask("SELECT count(*) FROM operations.audit"), "1");

    *world.others.down.lock().unwrap() = true;
    assert!(world.module.tick(&mut context).await.is_err());
    assert!(world.others.alerts.lock().unwrap().is_empty());
    world
        .db
        .psql(
            "postgres",
            &[
                "ALTER TABLE operations.audit DISABLE TRIGGER USER",
                "UPDATE operations.audit SET at = at - interval '61 seconds'",
                "ALTER TABLE operations.audit ENABLE TRIGGER USER",
            ],
        )
        .unwrap();
    assert!(world.module.tick(&mut context).await.is_err());
    assert_eq!(
        *world.others.alerts.lock().unwrap(),
        ["ops.auditUndelivered"]
    );
    *world.others.down.lock().unwrap() = false;
    world.module.tick(&mut context).await.unwrap();
    world.module.tick(&mut context).await.unwrap();
    let stored = world.others.watched.lock().unwrap().clone();
    assert_eq!(stored.iter().map(|r| r.seq).collect::<Vec<_>>(), [1]);
    assert_eq!(
        world.db.ask("SELECT max(seq) FROM operations.delivery"),
        "1"
    );
}

/// The rights of the role `auditor` in section 14 of the document.
const AUDITOR: &[&str] = &[
    "wallet.ops.search",
    "wallet.ops.view",
    "wallet.ops.view.protected",
    "wallet.ops.audit.view",
    "wallet.ops.audit.export",
    "wallet.ops.system.view",
];

/// Own customer views and searches for them, and exports.
const ALLOWED: &[&str] = &[
    "SearchCustomers",
    "OpenCustomer",
    "CloseCustomer",
    "GetCustomerSection",
    "RevealValue",
    "RequestExport",
];

#[allow(
    clippy::disallowed_methods,
    reason = "the test builds the evidence that the request layer would"
)]
fn reaches(operation: &'static kit_contract::Operation) -> bool {
    let rights = AUDITOR.iter().map(|right| Code::parse(right).unwrap());
    let signed = Signed::proven(StaffId::parse(ME).unwrap(), rights)
        .with_reason(PersonalText::new("work".to_owned()))
        .proven_twice(StaffId::parse("stf_01m8qedc00e008000000000004").unwrap())
        .unwrap();
    let cell = CellId::parse("cel_01m8qedc00e008000000000001").unwrap();
    let deadline = Instant::from_unix_millis(4_000_000_000_000).unwrap();
    let asked = Call::new(Principal::staff(cell, signed), deadline)
        .with_key(kit_contract::UuidText::parse("00000000-0000-4000-8000-000000000005").unwrap())
        .with_features([operation.feature]);
    admitted_by(operation, &asked)
}

fn admitted_by(operation: &'static kit_contract::Operation, call: &Call) -> bool {
    use operations::op;
    macro_rules! any {
        ($($op:ident)+) => {
            match operation.name {
                $(stringify!($op) => Admitted::<op::$op>::check(call).is_ok(),)+
                other => panic!("an operation that the test does not know: {other}"),
            }
        };
    }
    let _ = <op::CloseCustomer as Declared>::OPERATION;
    any!(SearchCustomers OpenCustomer CloseCustomer GetCustomerSection RevealValue
        ConfirmPresence PrepareAction RejectAction ApproveAction ClaimItem TakeNext
        ReleaseItem HandOverItem EscalateItem CommentItem LinkItems DecideItem
        ApproveDecision ReturnItem PrepareAdjustment WithdrawAdjustment EnterAmount
        ApproveAdjustment RejectAdjustment RequestExport DownloadExport PrepareBulk
        ApproveBulk RepeatJob StopJob SignChecklist WriteShiftNote AcknowledgeShiftNote
        PublishAnnouncement DeclareStaffLink PutFilter EndFilter)
}

// Verifies: OPS-006.
#[test]
fn an_auditor_reaches_no_change_but_views_and_exports() {
    let reached: Vec<&str> = OPERATIONS
        .iter()
        .filter(|o| o.changes() && reaches(o))
        .map(|o| o.name)
        .collect();
    let beyond: Vec<&&str> = reached.iter().filter(|n| !ALLOWED.contains(n)).collect();
    assert!(beyond.is_empty(), "{beyond:?}");
    assert!(reached.contains(&"OpenCustomer"));
}
