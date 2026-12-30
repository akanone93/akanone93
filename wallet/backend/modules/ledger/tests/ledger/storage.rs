// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! An old month on cheaper storage.

use ledger::LedgerProofKind::Full;
use ledger::{LedgerMoment, LedgerProofResult, ListLinesRequest};

use crate::reading::NO_LINES;
use crate::world::{World, date};

const PARTS: &str = "SELECT count(*) FROM pg_class AS c JOIN pg_tablespace AS s \
    ON s.oid = c.reltablespace WHERE s.spcname = 'cheap' \
    AND c.relnamespace = 'ledger'::regnamespace";

fn moved(world: &World, month: &str) -> Result<String, String> {
    let statement = format!("SELECT ledger.move_month('{month}', 'cheap')");
    world.db.psql("postgres", &[&statement])
}

// Verifies: LED-091 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_moved_month_reads_proves_and_refuses_as_before() {
    let world = World::new().await;
    let cheap = "CREATE TABLESPACE cheap LOCATION ''";
    let place = ["SET allow_in_place_tablespaces = on", cheap];
    world.db.psql("postgres", &place).unwrap();
    let (wallet, bank) = world.funded(900).await;
    let busy = world.busy_account().await;
    let first = world.transfer("a", wallet, bank, 5);
    world.post(&first).await.unwrap();
    let second = world.transfer("b", wallet, busy, 7);
    world.post(&second).await.unwrap();
    world.roll_up().await;
    world.seal().await.unwrap();

    // Neither the running month moves, nor one with a day that is not closed.
    assert!(
        moved(&world, "2026-03-10")
            .unwrap_err()
            .contains("not closed")
    );
    world.turn("2026-04-01").await;
    assert!(
        moved(&world, "2026-03-10")
            .unwrap_err()
            .contains("not closed")
    );
    assert_eq!(world.close_due().await, Vec::<String>::new());
    for month in ["2026-04-01", "2026-05-01", "2025-01-01"] {
        assert!(moved(&world, month).unwrap_err().contains("not closed"));
    }
    assert_eq!(world.db.ask(PARTS), "0");

    let of_day = ListLinesRequest {
        business_date: Some(date("2026-03-10")),
        ..NO_LINES
    };
    let evening = || LedgerMoment::BusinessDate(date("2026-03-10"));
    let lines = world.all_lines(of_day.clone()).await;
    let export = world.export("2026-03-10").await.unwrap();
    let balance = world.balances_at(wallet, evening()).await.unwrap();
    let stored = world.stored();
    assert_eq!(lines.len(), 6);

    // Five tables and every index of theirs.
    let parts = "SELECT count(*) FROM pg_class AS c WHERE c.relnamespace = 'ledger'::regnamespace \
        AND (c.relname LIKE '%\\_2026\\_03' OR c.oid IN (SELECT x.indexrelid FROM pg_index AS x \
        JOIN pg_class AS t ON t.oid = x.indrelid WHERE t.relname LIKE '%\\_2026\\_03'))";
    let parts = world.db.ask(parts);
    assert!(parts.parse::<u32>().unwrap() > 10);
    assert_eq!(moved(&world, "2026-03-31").unwrap().trim(), parts);
    assert_eq!(world.db.ask(PARTS), parts);

    assert_eq!(world.stored(), stored);
    assert_eq!(world.all_lines(of_day).await, lines);
    assert_eq!(world.export("2026-03-10").await.unwrap(), export);
    let after = world.balances_at(wallet, evening()).await.unwrap();
    assert_eq!(after, balance);
    // The original is found by its key, and money still moves.
    world.post(&first).await.unwrap();
    assert_eq!(world.stored(), stored);
    let next = world.transfer("c", wallet, bank, 1);
    world.post(&next).await.unwrap();
    assert_eq!(world.prove(Full).await.result, LedgerProofResult::Succeeded);

    // The guards moved with the rows, and the proof still sees a change behind them.
    for statement in [
        "UPDATE ledger.line_2026_03 SET amount = amount + 1",
        "DELETE FROM ledger.journal_2026_03",
        "TRUNCATE ledger.line_2026_03",
    ] {
        assert!(
            world.db.psql("postgres", &[statement]).is_err(),
            "{statement}"
        );
    }
    world.tamper("UPDATE ledger.line_2026_03 SET amount = 6 WHERE amount = 5 AND side = 'debit'");
    assert_eq!(world.prove(Full).await.result, LedgerProofResult::Failed);
}

// Verifies: LED-091 (I). The roles of the module move nothing.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_owner_moves_a_month() {
    let world = World::new().await;
    for role in ["ledger_read", "ledger_write"] {
        let role = format!("SET ROLE {role}");
        let call = "SELECT ledger.move_month('2026-03-10', 'pg_default')";
        let answer = world.db.psql("postgres", &[&role, call]).unwrap_err();
        assert!(answer.contains("permission denied"), "{answer}");
    }
}
