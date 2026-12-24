// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one way to an external system through four pieces.

use connectors::{Alarm, ConnectorApi, ConnectorError, ConnectorUse, ListRoutesRequest, op};
use kit_contract::testing::admitted;
use kit_contract::{Caller, Code, Refusal};

use crate::world::{World, good, identity, registration};

async fn available(world: &World) -> bool {
    let admitted = admitted::<op::ListRoutes>(Caller::System).unwrap();
    let request = ListRoutesRequest {
        r#type: Code::parse("payment_network").unwrap(),
    };
    let mut ctx = world.context();
    let routes = world
        .module
        .list_routes(&mut ctx, &admitted, request)
        .await
        .unwrap()
        .routes;
    routes[0].available
}

// Verifies: CNX-002.
#[tokio::test]
async fn a_program_or_gate_with_another_identity_is_refused() {
    let world = World::new().await;
    world.open("net-a").await;
    assert!(available(&world).await);
    let mut ctx = world.context();
    *world.around.sim.identity.lock().unwrap() = identity("intruder");
    let refused = world.module.check(&mut ctx, "net-a").await.unwrap_err();
    let wanted: Refusal<ConnectorError> = ConnectorError::SenderNotProven.into();
    assert_eq!(format!("{refused:?}"), format!("{wanted:?}"));
    assert_eq!(world.health("net-a"), "closed gate");
    assert!(!available(&world).await);
    *world.around.sim.identity.lock().unwrap() = identity("program");
    let mut answer = good(&registration("net-a"));
    answer.said.gate = identity("intruder");
    *world.around.sim.health.lock().unwrap() = Some(answer);
    world.module.check(&mut ctx, "net-a").await.unwrap_err();
    let alarms = world.around.alarms.lock().unwrap().clone();
    assert_eq!(
        alarms,
        vec![("net-a".to_owned(), Alarm::SenderNotProven); 2]
    );
}

// Verifies: CNX-004.
// Example: CNX-004/a.
#[tokio::test]
async fn a_program_that_differs_from_its_registration_closes_the_connector() {
    let world = World::new().await;
    world.open("net-a").await;
    let registered = registration("net-a");
    let mut ctx = world.context();
    let changes: [fn(&mut connectors::HealthAnswer); 4] = [
        |a| a.said.version = "1.4.1".to_owned(),
        |a| a.said.build_id = [1; 32],
        |a| a.said.operations.push("RefundAll".to_owned()),
        |a| a.said.digest = [1; 32],
    ];
    for change in changes {
        let mut answer = good(&registered);
        change(&mut answer);
        *world.around.sim.health.lock().unwrap() = Some(answer);
        world.module.check(&mut ctx, "net-a").await.unwrap();
        assert_eq!(world.health("net-a"), "closed manifest_differs");
    }
    assert!(!available(&world).await);
    assert_eq!(world.around.alarms.lock().unwrap().len(), 4);
    *world.around.sim.health.lock().unwrap() = Some(good(&registered));
    world.module.check(&mut ctx, "net-a").await.unwrap();
    assert_eq!(world.health("net-a"), "degraded -");
}

// Verifies: CNX-036.
#[tokio::test]
async fn the_database_refuses_changes_that_are_not_drawn() {
    let world = World::new().await;
    world.open("net-a").await;
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'connector.Check', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let role = "SET LOCAL ROLE connector_write";
    for statement in [
        "UPDATE connector.registration SET use = 'prepared'",
        "UPDATE connector.registration SET next_request_number = 0",
        "UPDATE connector.health SET state = 'paused', reason = 'breaker'",
        "DELETE FROM connector.health",
    ] {
        let refused = world
            .db
            .psql("connector", &["BEGIN", cause, role, statement, "COMMIT"]);
        assert!(refused.is_err(), "{statement}");
    }
    // A change that skips a step is refused by the module as well.
    let mut ctx = world.context();
    let registered = registration("net-a");
    let back = world
        .module
        .register(&mut ctx, &registered, ConnectorUse::Retired)
        .await;
    assert!(back.is_err());
}

// Verifies: CNX-001.
#[test]
fn no_other_module_carries_a_client_that_could_reach_an_external_system() {
    let modules = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap();
    let clients = [
        "reqwest", "hyper", "ureq", "lettre", "russh", "quinn", "tonic", "\"net\"",
    ];
    let mut seen = 0;
    for entry in std::fs::read_dir(modules).unwrap() {
        let path = entry.unwrap().path().join("Cargo.toml");
        let manifest = std::fs::read_to_string(&path).unwrap();
        let shipped = manifest.split("[dev-dependencies]").next().unwrap();
        for client in clients {
            assert!(!shipped.contains(client), "{}: {client}", path.display());
        }
        seen += 1;
    }
    assert!(seen > 5);
}
