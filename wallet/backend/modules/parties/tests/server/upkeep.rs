// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Keys in the memory of several replicas, keys wrapped anew, and rights of blocked parties.

use std::time::Duration;

use parties::{PartyApi, op};
use serde_json::json;

use crate::world::{World, local, system, told};

async fn right(world: &World, party: &str) -> String {
    let body = json!({"partyId": party, "forRef": "pty_01jv000000e00800000000000a",
        "right": "pay"});
    let admitted = system::<op::CheckRight>();
    let request = crate::world::request(body);
    let answer = world
        .parties
        .check_right(&mut world.context(), &admitted, request)
        .await;
    told(answer).map(|_| ()).unwrap_err()
}

// Verifies: PTY-007.
#[tokio::test]
async fn a_party_has_no_right_and_a_blocked_one_says_so() {
    let world = World::new().await;
    let party = world.person("Abe", "Kebede", "1990-04-02").await.unwrap();
    world.status(&party, "ACTIVE", "done").await.unwrap();
    assert!(right(&world, &party).await.starts_with("WLT-1318"));
    world.status(&party, "RESTRICTED", "court").await.unwrap();
    assert!(right(&world, &party).await.starts_with("WLT-1318"));
    let published = world.events.0.lock().unwrap();
    let states = published.iter().filter(|(subject, event)| {
        subject == &party && matches!(event, parties::PartyEvent::StatusChanged(_))
    });
    assert_eq!(states.count(), 2);
}

// Verifies: PTY-015, PTY-013.
#[tokio::test]
async fn every_replica_drops_the_keys_of_an_erased_party_and_wraps_the_rest_anew() {
    let world = World::new().await;
    let gone = world.person("Abe", "Kebede", "1990-04-02").await.unwrap();
    let kept = world.person("Sara", "Alemu", "1991-05-03").await.unwrap();
    let keys = local(&[1], &world.clock, &world.random, 1000);
    let other = world.again(keys, Duration::from_secs(2));
    let born = Some("1990-04-02");
    let found = world.search(&other, &["Abe"], born).await.unwrap();
    assert_eq!(found.len(), 1);
    let mut ctx = world.context();
    assert_eq!(other.drop_erased_keys(&mut ctx).await.unwrap(), 0);
    world.erase(&gone).await.unwrap();
    assert_eq!(other.drop_erased_keys(&mut ctx).await.unwrap(), 1);
    assert_eq!(other.drop_erased_keys(&mut ctx).await.unwrap(), 0);
    let keys = local(&[1, 2], &world.clock, &world.random, 1000);
    let newer = world.again(keys, Duration::from_secs(2));
    newer.upkeep(&mut ctx).await.unwrap();
    let versions = "SELECT string_agg(key_version::text, ',') FROM party.party \
        WHERE state <> 'erased'";
    assert_eq!(world.sql(versions), "2");
    let found = world.search(&newer, &["Sara"], Some("1991-05-03")).await;
    assert_eq!(found.unwrap()[0].0, kept);
}
