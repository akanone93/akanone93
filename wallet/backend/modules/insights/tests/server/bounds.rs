// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A figure that would be made from a part of its rows is refused.

use insights::{Counterparty, Entry};
use serde_json::json;

use crate::others::entry;
use crate::world::{World, person};

// Verifies: INS-020, INS-023, INS-031.
#[tokio::test(flavor = "multi_thread")]
async fn a_sum_over_more_rows_than_are_read_is_refused_and_never_cut() {
    let world = World::new().await;
    let second = Entry {
        counterparty: Some(Counterparty::Outside("shop-2".to_owned())),
        ..entry(2, 100, "2026-12-02")
    };
    world
        .synced(vec![entry(1, 100, "2026-12-01"), second])
        .await;
    let budget = crate::budgets::budget("total", 1000);
    world.ask("SetBudget", 1, budget).await.unwrap();
    let month = json!({ "month": "2026-12-01" });
    let requests = [
        ("GetOverview", json!({})),
        ("GetSpending", month.clone()),
        ("ListBudgets", json!({})),
        ("Export", json!({ "position": 0 })),
    ];
    // Exactly as many rows as there are pass.
    let exact = world.changed(|settings| {
        settings.sum_rows = 2;
        settings.export_rows = 2;
    });
    for (name, request) in &requests {
        exact.ask(name, 2, request.clone()).await.unwrap();
    }
    let short = world.changed(|settings| {
        settings.sum_rows = 1;
        settings.export_rows = 1;
    });
    for (name, request) in requests {
        let done = short.ask(name, 3, request).await;
        assert_eq!(done, Err("WLT-0018".to_owned()), "{name}");
    }
    // A calculation that cannot sum everything writes nothing.
    short
        .others
        .said()
        .history
        .push(entry(3, 100, "2026-12-03"));
    let mut context = short.context();
    assert!(short.module.sync(&mut context, person(), 5).await.is_err());
    assert_eq!(world.one("SELECT count(*) FROM insight.entry"), "2");
}
