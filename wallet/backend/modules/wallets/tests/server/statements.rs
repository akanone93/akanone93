// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements of safeguarded accounts, written as the role of the module.

use crate::world::World;

/// Offers a version with the rights of the module and returns the outcome word.
fn put(
    world: &World,
    account: &str,
    date: &str,
    version: u32,
    opening: i64,
    closing: i64,
) -> String {
    let offered = format!(
        "SELECT 'word=' || wallet.put_statement('{account}', '{date}', {version}, 'ETB',
             {opening}, {closing}, '{opening}:{closing}')"
    );
    let answer = world.as_module(&offered).unwrap();
    let said = answer.split("word=").nth(1).unwrap();
    said.split_whitespace().next().unwrap().to_owned()
}

// Verifies: WAL-054.
#[tokio::test(flavor = "multi_thread")]
async fn a_version_is_taken_once_and_leaves_no_gap() {
    let world = World::new().await;
    let other = crate::stage::uuid(&world.account("2400", None).await.to_string());
    let bank = crate::stage::uuid(&world.bank().await.to_string());
    let put = |date, version, opening, closing| put(&world, &bank, date, version, opening, closing);
    assert_eq!(
        super::statements::put(&world, &other, "2026-12-01", 1, 0, 1),
        "refused"
    );
    assert_eq!(put("2026-12-01", 1, 0, 100), "done");
    assert_eq!(put("2026-12-01", 1, 0, 100), "repeat");
    assert_eq!(put("2026-12-01", 1, 0, 101), "refused");
    assert_eq!(put("2026-12-01", 3, 0, 100), "refused");
    assert_eq!(put("2026-12-02", 1, 99, 120), "refused");
    assert_eq!(put("2026-12-01", 2, 0, 110), "done");
    // The day after starts where the latest version of the day before ended.
    assert_eq!(put("2026-12-02", 1, 100, 120), "refused");
    assert_eq!(put("2026-12-02", 1, 110, 120), "done");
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
