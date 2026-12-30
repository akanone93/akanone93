// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rule of the database for an unknown outcome that staff settle (MOV-025).

use crate::sea::uuid;
use crate::world::World;

// Verifies: MOV-025 (S).
#[tokio::test(flavor = "multi_thread")]
async fn the_module_cannot_write_a_verdict_of_one_person() {
    let world = World::new().await;
    let alice = world.person(100_000).await;
    let sent = world.send_out(&alice, 10_000).await;
    let id = uuid(sent.movement_id);
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'movement.Test', \
        decode(repeat('01', 16), 'hex'), sha256('r'), 'test', NULL, NULL)";
    let by_hand = |change: &str| {
        let role = "SET ROLE movement_write";
        world
            .db
            .psql("engine", &["BEGIN", cause, role, change, "COMMIT"])
    };
    let late = 9_000_000_000_000_i64;
    for staff in ["ARRAY['one']", "ARRAY['one', 'one']"] {
        let resolve = format!(
            "SELECT movement.resolve('{id}', true, sha256('x'), NULL, {staff}, 'r', {late}, 1)"
        );
        let refused = by_hand(&resolve).unwrap_err();
        assert!(refused.contains("verdict_staff"), "{refused}");
    }
    let direct = format!(
        "INSERT INTO movement.verdict (movement_id, done, source, proof, at_ms, cause_id) \
         VALUES ('{id}', true, 'answer', sha256('x'), 1, '{id}')"
    );
    let refused = by_hand(&direct).unwrap_err();
    assert!(refused.contains("permission denied"), "{refused}");
    assert_eq!(world.count("movement.verdict"), "0");
}
