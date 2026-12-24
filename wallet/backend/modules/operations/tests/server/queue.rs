// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The queues: what is put, who may claim it, and that one person holds it.

use kit_contract::shared::queue::{
    PutRequest, QueueItem, QueueKind, QueuePriority, StaffQueue, WithdrawRequest, op as queue,
};
use kit_contract::{Code, EntityRef, Halt, Module};
use kit_db::Cause;
use kit_ids::PartyId;
use operations::{
    ClaimItemRequest, ClaimItemResponse, OpsApi, OpsError, OpsPriority, TakeNextRequest, op,
};

use crate::world::{ME, OTHER, PARTY, World, module_call, staff};

pub(crate) async fn put(
    world: &World,
    module: Module,
    id: &str,
    priority: QueuePriority,
    party: bool,
) -> bool {
    let item = QueueItem {
        id: Code::parse(id).unwrap(),
        kind: QueueKind::HeldMovements,
        subject_id: EntityRef::parse("mov_01m8qedc00e008000000000001").unwrap(),
        party_id: party.then(|| PartyId::parse(PARTY).unwrap()),
        priority,
        deadline_at: None,
        reason_code: Code::parse("rule").unwrap(),
    };
    let admitted = module_call::<queue::Put>(module);
    let mut context = world.context();
    let engine = &world.module;
    context
        .transaction_boxed(Cause::operation("risk.PutItem"), |tx| {
            let (admitted, item) = (&admitted, item.clone());
            Box::pin(async move {
                let done = engine.put(tx, admitted, PutRequest { item }).await;
                Ok::<_, kit_db::DbError>(done.is_ok())
            })
        })
        .await
        .unwrap_or(false)
}

pub(crate) async fn claim(
    world: &World,
    person: &str,
    id: &str,
) -> Result<ClaimItemResponse, Halt<OpsError>> {
    let admitted = staff::<op::ClaimItem>(person, &["wallet.ops.queue.work"]);
    let request = ClaimItemRequest {
        item_id: Code::parse(id).unwrap(),
    };
    let mut context = world.context();
    world
        .module
        .claim_item(&mut context, &admitted, request)
        .await
}

async fn next(world: &World, person: &str) -> Option<String> {
    let admitted = staff::<op::TakeNext>(person, &["wallet.ops.queue.work"]);
    let request = TakeNextRequest { kind: None };
    let mut context = world.context();
    let taken = world
        .module
        .take_next(&mut context, &admitted, request)
        .await;
    taken
        .unwrap()
        .item
        .map(|item| item.item_id.as_str().to_owned())
}

fn is<T>(found: &Result<T, Halt<OpsError>>, wanted: OpsError) -> bool {
    let wanted: Halt<OpsError> = wanted.into();
    found.as_ref().err().map(|e| format!("{e:?}")) == Some(format!("{wanted:?}"))
}

// Verifies: OPS-040, OPS-041.
#[tokio::test]
async fn an_owner_puts_one_item_and_a_repeat_only_raises_it() {
    let world = World::new().await;
    assert!(!put(&world, Module::Support, "a", QueuePriority::Low, false).await);
    for priority in [
        QueuePriority::Normal,
        QueuePriority::Critical,
        QueuePriority::Low,
    ] {
        assert!(put(&world, Module::Risk, "a", priority, false).await);
    }
    let kept = "SELECT count(*) || ' ' || min(priority) FROM operations.item";
    assert_eq!(world.db.ask(kept), "1 0");
    // The same ID with another customer is another item.
    assert!(!put(&world, Module::Risk, "a", QueuePriority::Low, true).await);
    let item = claim(&world, ME, "a").await.unwrap().item;
    assert_eq!(item.priority, OpsPriority::Critical);
}

// Verifies: OPS-042.
// Example: OPS-042/a.
#[tokio::test(flavor = "multi_thread")]
async fn two_persons_never_hold_one_item() {
    let world = World::new().await;
    assert!(put(&world, Module::Risk, "a", QueuePriority::Normal, false).await);
    let (first, second) = tokio::join!(claim(&world, ME, "a"), claim(&world, OTHER, "a"));
    assert_eq!(
        [first.is_ok(), second.is_ok()]
            .iter()
            .filter(|ok| **ok)
            .count(),
        1
    );
    let (winner, refused) = if first.is_ok() {
        (ME, second)
    } else {
        (OTHER, first)
    };
    assert!(is(&refused, claimed()));
    assert!(claim(&world, winner, "a").await.is_ok());
    let held = world.db.ask("SELECT claimed_by FROM operations.item");
    assert_eq!(held, winner);
}

fn claimed() -> OpsError {
    let role = Code::parse("fraud_analyst").unwrap();
    OpsError::ItemClaimed { role }
}

pub(crate) fn write_as_the_module(world: &World, statement: &str) -> Result<String, String> {
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'ops.ClaimItem', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let role = "SET LOCAL ROLE operations_write";
    world
        .db
        .psql("postgres", &["BEGIN", cause, role, statement, "COMMIT"])
}

// Verifies: OPS-042, OPS-043.
// Example: OPS-043/a.
#[tokio::test]
async fn a_claim_is_never_moved_and_ends_only_when_idle() {
    let world = World::new().await;
    assert!(put(&world, Module::Risk, "a", QueuePriority::Normal, false).await);
    claim(&world, ME, "a").await.unwrap();
    let moved = format!("UPDATE operations.item SET claimed_by = '{OTHER}'");
    assert!(write_as_the_module(&world, &moved).is_err());
    assert!(write_as_the_module(&world, "DELETE FROM operations.item").is_err());
    let age = "UPDATE operations.item SET last_activity_at = now() - interval";
    // Four minutes: under the smallest timeout there is.
    write_as_the_module(&world, &format!("{age} '4 minutes'")).unwrap();
    assert!(is(&claim(&world, OTHER, "a").await, claimed()));
    write_as_the_module(&world, &format!("{age} '6 minutes'")).unwrap();
    assert!(claim(&world, OTHER, "a").await.is_ok());
}

// Verifies: OPS-046.
#[tokio::test]
async fn nobody_is_given_an_item_about_the_own_record() {
    let world = World::new().await;
    assert!(put(&world, Module::Risk, "own", QueuePriority::Critical, true).await);
    assert!(put(&world, Module::Risk, "other", QueuePriority::Low, false).await);
    let row = format!(
        "INSERT INTO operations.staff_link VALUES (gen_random_uuid(), '{ME}', '{PARTY}', \
         'relative', 'south', now() - interval '1 day', NULL)"
    );
    write_as_the_module(&world, &row).unwrap();
    assert!(is(&claim(&world, ME, "own").await, OpsError::OwnDecision));
    assert_eq!(next(&world, ME).await.as_deref(), Some("other"));
    assert_eq!(next(&world, ME).await, None);
    assert_eq!(next(&world, OTHER).await.as_deref(), Some("own"));
}

// Verifies: OPS-045.
#[tokio::test]
async fn the_next_item_is_the_oldest_of_the_highest_priority() {
    let world = World::new().await;
    for (id, priority) in [
        ("normal", QueuePriority::Normal),
        ("high-first", QueuePriority::High),
        ("high-second", QueuePriority::High),
    ] {
        assert!(put(&world, Module::Risk, id, priority, false).await);
    }
    for wanted in ["high-first", "high-second", "normal"] {
        assert_eq!(next(&world, ME).await.as_deref(), Some(wanted));
    }
}

// Verifies: OPS-040.
#[tokio::test]
async fn only_the_owner_withdraws_an_item() {
    let world = World::new().await;
    assert!(put(&world, Module::Risk, "a", QueuePriority::Normal, false).await);
    for (module, state) in [(Module::Support, "new"), (Module::Risk, "decided")] {
        let admitted = module_call::<queue::Withdraw>(module);
        let mut context = world.context();
        let engine = &world.module;
        context
            .transaction_boxed(Cause::operation("risk.WithdrawItem"), |tx| {
                let admitted = &admitted;
                Box::pin(async move {
                    let id = Code::parse("a").unwrap();
                    engine
                        .withdraw(tx, admitted, WithdrawRequest { id })
                        .await
                        .unwrap();
                    Ok::<_, kit_db::DbError>(())
                })
            })
            .await
            .unwrap();
        assert_eq!(world.db.ask("SELECT state FROM operations.item"), state);
    }
    assert!(is(&claim(&world, ME, "a").await, claimed()));
}

// Verifies: OPS-042.
#[tokio::test]
async fn a_refused_claim_is_told_and_names_the_role_of_the_holder() {
    let world = World::new().await;
    assert!(put(&world, Module::Risk, "a", QueuePriority::Normal, true).await);
    claim(&world, ME, "a").await.unwrap();
    let refused = claim(&world, OTHER, "a").await.unwrap_err();
    assert!(format!("{refused:?}").contains("WLT-2510"), "{refused:?}");
    let Halt::Module(error) = refused else {
        panic!("not a refusal of the module");
    };
    assert_eq!(error, claimed());
    let told = "SELECT count(*) FROM operations.kit_outbox";
    assert_eq!(world.db.ask(told), "1");
}
