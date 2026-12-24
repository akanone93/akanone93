// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements of safeguarded accounts, written as the role of the module.

use crate::world::World;

/// Offers a version with the rights of the module and returns the outcome word.
fn put(world: &World, date: &str, version: u32, opening: i64, closing: i64) -> String {
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'wallet.PutStatement', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let account = "0192f0c1-0000-4000-8000-00000000000a";
    let offered = format!(
        "SELECT 'word=' || wallet.put_statement('{account}', '{date}', {version}, 'XAF',
             {opening}, {closing}, '{opening}:{closing}')"
    );
    let role = "SET LOCAL ROLE wallet_write";
    let answer = world
        .db
        .psql("engine", &["BEGIN", cause, role, &offered, "COMMIT"])
        .unwrap();
    let said = answer.split("word=").nth(1).unwrap();
    said.split_whitespace().next().unwrap().to_owned()
}

// Verifies: WAL-054.
#[tokio::test(flavor = "multi_thread")]
async fn a_version_is_taken_once_and_leaves_no_gap() {
    let world = World::new().await;
    assert_eq!(put(&world, "2026-12-01", 1, 0, 100), "done");
    assert_eq!(put(&world, "2026-12-01", 1, 0, 100), "repeat");
    assert_eq!(put(&world, "2026-12-01", 1, 0, 101), "refused");
    assert_eq!(put(&world, "2026-12-01", 3, 0, 100), "refused");
    assert_eq!(put(&world, "2026-12-02", 1, 99, 120), "refused");
    assert_eq!(put(&world, "2026-12-01", 2, 0, 110), "done");
    // The day after starts where the latest version of the day before ended.
    assert_eq!(put(&world, "2026-12-02", 1, 100, 120), "refused");
    assert_eq!(put(&world, "2026-12-02", 1, 110, 120), "done");
    for statement in [
        "UPDATE wallet.statement SET closing = 1",
        "DELETE FROM wallet.statement",
    ] {
        let refused = world.db.psql("engine", &[statement]).unwrap_err();
        assert!(refused.contains("permission denied"), "{refused}");
    }
    let kept = world.db.ask("SELECT count(*) FROM wallet.statement");
    assert_eq!(kept.trim(), "3");
}
