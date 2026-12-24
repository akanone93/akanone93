// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Several connectors of one type: a call stays where it was stored, one release switches.

use connectors::{ConnectorUse as Use, Registration};
use kit_contract::{Code, Module};

use crate::calls::{key, payment, round, state, store, stored};
use crate::sim::Mode;
use crate::world::{World, registration};

const DAY: i64 = 86_400_000;

fn pair(first: Use, second: Use) -> [(Registration, Use); 2] {
    [
        (registration("net-a"), first),
        (registration("sms-a"), second),
    ]
}

async fn both() -> World {
    let world = World::new().await;
    world.open("net-a").await;
    let mut ctx = world.context();
    let prepared = registration("sms-a");
    world
        .module
        .register(&mut ctx, &prepared, Use::Prepared)
        .await
        .unwrap();
    for _ in 0..3 {
        world.module.check(&mut ctx, "sms-a").await.unwrap();
    }
    world
}

fn uses(world: &World) -> String {
    world.db.ask(
        "SELECT string_agg(connector_id || ':' || use, ' ' ORDER BY connector_id) \
         FROM connector.registration",
    )
}

// Verifies: CNX-110, CNX-111, CNX-112.
// Example: CNX-111/a.
#[tokio::test]
async fn a_release_switches_in_one_step_and_open_work_stays() {
    let world = both().await;
    world.around.sim.set(Mode::Lost);
    let open = crate::calls::pay(&world, 1).await;
    round(&world).await;
    assert!(state(&world, &open).starts_with("unknown"));

    let mut ctx = world.context();
    // Half of a release does not take effect.
    let broken = pair(Use::Draining, Use::Draining);
    let refused = world.module.release(&mut ctx, &broken).await;
    assert!(format!("{refused:?}").contains("1613"), "{refused:?}");
    assert_eq!(uses(&world), "net-a:active sms-a:prepared");
    world
        .module
        .release(&mut ctx, &pair(Use::Draining, Use::Active))
        .await
        .unwrap();
    assert_eq!(uses(&world), "net-a:draining sms-a:active");

    // The same movement does not pay through the second after an unknown answer of the first.
    let number = key(2);
    let mut again = payment(1, &number);
    again.connector = "sms-a";
    let second = store(&world, Module::Movement, stored(&world, &again, "{}")).await;
    assert!(second.is_err(), "{second:?}");
    // Nor does the same request key move the call.
    let number = key(1);
    let mut moved = stored(&world, &payment(1, &number), "{}");
    moved.connector_id = Code::parse("sms-a").unwrap();
    assert!(store(&world, Module::Movement, moved).await.is_err());
    assert_eq!(world.db.ask("SELECT count(*) FROM connector.call"), "1");
    let pushed = world.by_hand("UPDATE connector.call SET connector_id = 'sms-a'");
    assert!(pushed.unwrap_err().contains("never changes"));

    world.advance(8 * DAY);
    let drained = [(registration("net-a"), Use::Retired)];
    let early = world.module.release(&mut ctx, &drained).await;
    assert!(format!("{early:?}").contains("1616"), "{early:?}");
    let forced = world
        .by_hand("UPDATE connector.registration SET use = 'retired' WHERE connector_id = 'net-a'");
    assert!(forced.unwrap_err().contains("open work"));
}

// Verifies: CNX-112.
#[tokio::test]
async fn a_connector_drains_for_its_time_before_it_is_retired() {
    let world = both().await;
    let mut ctx = world.context();
    let switch = pair(Use::Draining, Use::Active);
    world.module.release(&mut ctx, &switch).await.unwrap();
    world.advance(7 * DAY - 1000);
    let drained = [(registration("net-a"), Use::Retired)];
    let early = world.module.release(&mut ctx, &drained).await;
    assert!(format!("{early:?}").contains("1616"), "{early:?}");
    world.advance(2000);
    world.module.release(&mut ctx, &drained).await.unwrap();
    assert_eq!(uses(&world), "net-a:retired sms-a:active");
}
