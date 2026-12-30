// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Deliveries name their target, and each target has slots and a breaker of its own.

use connectors::{
    ConnectorApi, ConnectorTargetWay, PutTargetRequest, RemoveTargetRequest, StoreCallRequest,
    TestTargetRequest, op,
};
use kit_contract::{Code, Hash, Module, PersonalText, UuidText};

use crate::calls::{BODY, admitted, built, key, round, state, store};
use crate::world::{START, World};

async fn put(world: &World, name: &str, host: &str) {
    let mut ctx = world.context();
    let caller = admitted::<op::PutTarget>(Module::Merchants);
    let request = PutTargetRequest {
        target_ref: Code::parse(name).unwrap(),
        connector_id: Code::parse("net-a").unwrap(),
        subject: None,
        way: ConnectorTargetWay::Sftp,
        host: PersonalText::new(host.to_owned()),
        port: 22,
        path: None,
        sign_in_name: None,
        host_key_sha256: Some(Hash::parse(&"a".repeat(64)).unwrap()),
        evidence: kit_contract::EntityRef::parse("apr_01m8qedc00e008000000000001").unwrap(),
    };
    world
        .module
        .put_target(&mut ctx, &caller, request)
        .await
        .unwrap();
}

async fn test(world: &World, name: &str) {
    let mut ctx = world.context();
    let caller = admitted::<op::TestTarget>(Module::Merchants);
    let request = TestTargetRequest {
        target_ref: Code::parse(name).unwrap(),
    };
    world
        .module
        .test_target(&mut ctx, &caller, request)
        .await
        .unwrap();
}

async fn active(world: &World, name: &str) {
    put(world, name, "files.example.org").await;
    test(world, name).await;
}

fn delivery(world: &World, n: u8, target: &str) -> StoreCallRequest {
    StoreCallRequest {
        connector_id: Code::parse("net-a").unwrap(),
        operation: Code::parse("DeliverFile").unwrap(),
        request_key: UuidText::parse(&key(n)).unwrap(),
        content_hash: Hash::parse(&world.module.content_hash([BODY].into_iter())).unwrap(),
        purpose: Some(Code::parse("enquiry").unwrap()),
        owner_ref: None,
        movement_id: None,
        subject: None,
        consent_id: None,
        send_before: kit_ids::Instant::from_unix_millis(START + 3_600_000).unwrap(),
        target_ref: Some(Code::parse(target).unwrap()),
    }
}

async fn deliver(world: &World, n: u8, target: &str) -> String {
    let owned = (key(n), built(None));
    world.around.book.built.lock().unwrap().push(owned);
    store(world, Module::Merchants, delivery(world, n, target))
        .await
        .unwrap()
}

fn reached(world: &World, target: &str) -> usize {
    let received = world.around.sim.received.lock().unwrap();
    received
        .iter()
        .filter(|r| r.target_ref.as_deref() == Some(target))
        .count()
}

// Verifies: CNX-076.
#[tokio::test]
async fn a_delivery_names_an_active_target_of_its_caller() {
    let world = World::new().await;
    world.open("net-a").await;
    active(&world, "acme-files").await;
    let refused = |request: StoreCallRequest, module: Module| {
        let world = &world;
        async move { format!("{:?}", store(world, module, request).await) }
    };
    // Of another module, unknown, not named, and named by what is no delivery.
    let other = refused(delivery(&world, 1, "acme-files"), Module::Transfers).await;
    assert!(other.contains("1619"), "{other}");
    let unknown = refused(delivery(&world, 1, "other-files"), Module::Merchants).await;
    assert!(unknown.contains("1619"), "{unknown}");
    let mut unnamed = delivery(&world, 1, "acme-files");
    unnamed.target_ref = None;
    let found = refused(unnamed, Module::Merchants).await;
    assert!(found.contains("1619"), "{found}");
    let mut notice = delivery(&world, 1, "acme-files");
    notice.operation = Code::parse("SendNotice").unwrap();
    let answer = refused(notice, Module::Merchants).await;
    assert!(answer.contains("WLT-0002"), "{answer}");
    let call = deliver(&world, 1, "acme-files").await;
    // The same key for another target is another request.
    active(&world, "more-files").await;
    let again = refused(delivery(&world, 1, "more-files"), Module::Merchants).await;
    assert!(
        again.contains("Refused") || again.contains("Err"),
        "{again}"
    );
    // The database holds the same rules against the role of the module.
    for change in [
        "UPDATE connector.call SET target_ref = 'more-files'".to_owned(),
        "UPDATE connector.call SET target_ref = NULL, target_version = NULL".to_owned(),
        "INSERT INTO connector.call (cause_id, id, connector_id, operation, mode, request_key, \
         request_number, owner, value, purpose, content_hash, state, created_at, target_ref, \
         target_version) SELECT cause_id, '01890000-0000-7000-8000-000000000001', connector_id, \
         operation, mode, '00000000-0000-4000-9000-000000000099', 999, 'transfers', value, \
         purpose, content_hash, state, created_at, target_ref, target_version \
         FROM connector.call"
            .to_owned(),
    ] {
        let refused = world.by_hand(&change).unwrap_err();
        assert!(!refused.contains("permission denied"), "{refused}");
    }
    round(&world).await;
    assert_eq!(reached(&world, "acme-files"), 1);
    assert_eq!(state(&world, &call), "done - -");
}

// Verifies: CNX-076.
// A target that is changed or removed after its approval gets nothing that was stored before.
#[tokio::test]
async fn a_call_for_a_changed_or_removed_target_is_never_sent() {
    let world = World::new().await;
    world.open("net-a").await;
    active(&world, "acme-files").await;
    active(&world, "old-files").await;
    let changed = deliver(&world, 1, "acme-files").await;
    let removed = deliver(&world, 2, "old-files").await;
    put(&world, "acme-files", "elsewhere.example.org").await;
    test(&world, "acme-files").await;
    let mut ctx = world.context();
    let caller = admitted::<op::RemoveTarget>(Module::Merchants);
    let request = RemoveTargetRequest {
        target_ref: Code::parse("old-files").unwrap(),
    };
    world
        .module
        .remove_target(&mut ctx, &caller, request)
        .await
        .unwrap();
    round(&world).await;
    assert!(world.around.sim.received.lock().unwrap().is_empty());
    assert_eq!(state(&world, &changed), "not_executed - WLT-1619");
    assert_eq!(state(&world, &removed), "not_executed - WLT-1619");
}

// Verifies: CNX-076, CNX-032, CNX-033.
// A target that never answers keeps only its own slots and opens only its own breaker.
#[tokio::test]
async fn a_slow_target_stops_no_other() {
    let world = World::new().await;
    world.open("net-a").await;
    active(&world, "slow-files").await;
    active(&world, "fast-files").await;
    *world.around.sim.stuck.lock().unwrap() = Some("slow-files".to_owned());
    world.around.settings.lock().unwrap().slots = 5;
    for n in 1..=8 {
        deliver(&world, n, "slow-files").await;
    }
    let fast = deliver(&world, 9, "fast-files").await;
    let mut ctx = world.context();
    // A round of six calls has room for the one of the other target.
    let mut running = world.module.send_due(&mut ctx, 6).await.unwrap();
    while running.join_next().await.is_some() {}
    assert_eq!(state(&world, &fast), "done - -");
    round(&world).await;
    let breaker = "SELECT string_agg(operation || ' ' || state, ',') FROM connector.breaker";
    assert_eq!(world.db.ask(breaker), "target:slow-files blocking");
    assert_eq!(world.health("net-a"), "healthy -");
    let sent = reached(&world, "slow-files");
    let next = deliver(&world, 10, "fast-files").await;
    round(&world).await;
    assert_eq!(state(&world, &next), "done - -");
    assert_eq!(reached(&world, "slow-files"), sent);
}
