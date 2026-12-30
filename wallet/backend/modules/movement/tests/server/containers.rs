// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rules of the database for a container, written as the role of the module (MOV-080).

use std::fmt::Write as _;

use movement::{ContainerLeaf, container_tree};

use crate::world::World;

const ID: &str = "0b000000-0000-4000-8000-000000000001";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        write!(out, "{byte:02x}").unwrap();
        out
    })
}

fn array(items: &[Vec<u8>]) -> String {
    let items: Vec<String> = items
        .iter()
        .map(|item| format!("decode('{}', 'hex')", hex(item)))
        .collect();
    format!("ARRAY[{}]", items.join(","))
}

fn leaves(count: u32) -> Vec<Vec<u8>> {
    (1..=count)
        .map(|n| {
            let leaf = ContainerLeaf {
                n,
                amount: 100,
                currency: "ETB",
                to: "account:1000",
                name: "A Name",
                salt: "c2FsdA",
            };
            leaf.bytes().unwrap()
        })
        .collect()
}

const CAUSE: &str = "SELECT kit.open_cause('by-hand', sha256('a'), 'movement.Test', \
    decode(repeat('01', 16), 'hex'), sha256('r'), 'test', NULL, NULL)";

fn by_hand(world: &World, change: &str) -> Result<String, String> {
    let role = "SET ROLE movement_write";
    world
        .db
        .psql("engine", &["BEGIN", CAUSE, role, change, "COMMIT"])
}

fn keep(
    world: &World,
    id: &str,
    count: usize,
    total: u64,
    sent: &[Vec<u8>],
) -> Result<String, String> {
    let (root, paths) = container_tree(&leaves(u32::try_from(count).unwrap())).unwrap();
    let call = format!(
        "SELECT movement.keep_container('{id}', 'ETB', {count}, {total}, \
         decode('{}', 'hex'), {}, {}, 1)",
        hex(root.as_bytes()),
        array(sent),
        array(&paths),
    );
    by_hand(world, &call)
}

// Verifies: MOV-080. Example: MOV-080/a (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_changed_item_is_refused_and_the_others_are_taken_once() {
    let world = World::new().await;
    let items = leaves(1_000);
    keep(&world, ID, 1_000, 100_000, &items).unwrap();
    // A repeat keeps nothing again; other content under the same ID is refused.
    keep(&world, ID, 1_000, 100_000, &items).unwrap();
    let other = keep(&world, ID, 999, 99_900, &items[..999]).unwrap_err();
    assert!(other.contains("container_other"), "{other}");
    assert_eq!(world.count("movement.container_item"), "1000");
    // The module cannot change an item, so the change is made by the administrator.
    let change = "UPDATE movement.container_item SET leaf = \
        convert_to(replace(convert_from(leaf, 'UTF8'), 'account:1000', 'account:2000'), 'UTF8') \
        WHERE n = 7";
    let denied = by_hand(&world, change).unwrap_err();
    assert!(denied.contains("permission denied"), "{denied}");
    let admin = ["BEGIN", CAUSE, change, "COMMIT"];
    world.db.psql("postgres", &admin).unwrap();
    let take = format!("SELECT movement.take_item('{ID}', n) FROM generate_series(1, 1000) AS n");
    by_hand(&world, &take).unwrap();
    by_hand(&world, &take).unwrap();
    let taken = "movement.container_item WHERE state = 'taken'";
    assert_eq!(world.count(taken), "999");
    let refused =
        "movement.container_item WHERE state = 'refused' AND reason = 'WLT-1114' AND n = 7";
    assert_eq!(world.count(refused), "1");
}

// Verifies: MOV-080 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_container_that_is_not_the_confirmed_one_is_not_kept() {
    let world = World::new().await;
    let items = leaves(5);
    let mut added = items.clone();
    added.push(items[0].clone());
    let mut repeated = items.clone();
    repeated[4] = items[3].clone();
    let mut changed = items.clone();
    changed[2] = String::from_utf8(items[2].clone())
        .unwrap()
        .replace("account:1000", "account:2000")
        .into_bytes();
    for (count, total, sent, why) in [
        (5, 500, added, "container_count"),
        (5, 500, repeated, "container_item"),
        (5, 500, changed, "container_root"),
        (5, 400, items, "container_total"),
    ] {
        let refused = keep(&world, ID, count, total, &sent).unwrap_err();
        assert!(refused.contains(why), "{why}: {refused}");
    }
    assert_eq!(world.count("movement.container"), "0");
}
