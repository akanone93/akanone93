// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Times of every page for a person of 20,000 entries among 200,000 of others (`INS-071`).
//! Run with `cargo test -p insights --test server -- --ignored load --nocapture`.

use std::time::Instant;

use kit_contract::Caller;
use kit_contract::testing::PERSON;
use serde_json::json;

use crate::interface::caller;
use crate::others::{ACCOUNT, account};
use crate::world::World;

/// Parties, their entries spread over three years, and the analyses that hold them.
fn seed(world: &World) {
    let person = format!("SELECT '{PERSON}' AS party, 20000 AS n");
    let others = "SELECT 'pty_' || lpad(p::text, 26, '0'), 1000 FROM generate_series(1, 200) AS p";
    world.one(&format!(
        "BEGIN;
         ALTER TABLE insight.status DISABLE TRIGGER USER;
         ALTER TABLE insight.tally DISABLE TRIGGER kit_z_cause;
         ALTER TABLE insight.tally DISABLE TRIGGER kit_added;
         ALTER TABLE insight.tally ALTER COLUMN cause_id SET DEFAULT gen_random_uuid();
         ALTER TABLE insight.entry DISABLE TRIGGER a_consent;
         ALTER TABLE insight.entry DISABLE TRIGGER kit_z_cause;
         ALTER TABLE insight.entry DISABLE TRIGGER kit_added;
         CREATE TEMP TABLE who ON COMMIT DROP AS {person} UNION ALL {others};
         INSERT INTO insight.status (party_id, state, consent_no, consent_record_id, synced_to,
             cause_id)
         SELECT party, 'ready', 0, 'cns_01jv000000e00800000000000a', now(), gen_random_uuid()
         FROM who;
         INSERT INTO insight.entry (entry_id, party_id, consent_no, state, direction, currency,
             amount, booked_on, receiver_key, category, source, kind, rule_version, account_id,
             cause_id)
         SELECT gen_random_uuid(), w.party, 0, 2, 'out', 'XAF', 100 + i % 900,
             date '2026-12-15' - (i % 1095),
             'h.' || encode(sha256(convert_to((i % 300)::text, 'UTF8')), 'hex'),
             (ARRAY['food.groceries', 'transport.public', 'shopping.general'])[1 + i % 3],
             CASE WHEN i % 50 = 0 THEN 'customer' ELSE 'type' END, 'plain', 1, '{ACCOUNT}',
             gen_random_uuid()
         FROM who AS w CROSS JOIN LATERAL generate_series(1, w.n) AS i;
         ALTER TABLE insight.status ENABLE TRIGGER USER;
         ALTER TABLE insight.entry ENABLE ALWAYS TRIGGER a_consent;
         ALTER TABLE insight.entry ENABLE ALWAYS TRIGGER kit_z_cause;
         ALTER TABLE insight.entry ENABLE ALWAYS TRIGGER kit_added;
         ALTER TABLE insight.tally ENABLE ALWAYS TRIGGER kit_z_cause;
         ALTER TABLE insight.tally ENABLE ALWAYS TRIGGER kit_added;
         COMMIT"
    ));
    world.one("ANALYZE");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a load run, not a check of behaviour"]
#[expect(
    clippy::disallowed_methods,
    clippy::print_stdout,
    reason = "a load run measures and prints its times"
)]
async fn load() {
    let world = World::new().await;
    seed(&world);
    world.others.said().accounts = Some(vec![account(ACCOUNT, 1_000_000)]);
    for (key, category) in (1..).zip(["total", "food", "transport"]) {
        let request = crate::budgets::budget(category, 1_000_000);
        world.ask("SetBudget", key, request).await.unwrap();
    }
    let pages = [
        ("GetOverview", json!({})),
        ("GetSpending", json!({})),
        ("ListBudgets", json!({})),
        ("ListRecurring", json!({})),
        ("GetForecast", json!({ "accountId": ACCOUNT })),
        ("GetYearSummary", json!({ "year": 2026 })),
        ("Export", json!({ "position": 0 })),
        ("GetQuality", json!({})),
    ];
    for (name, request) in pages {
        let kind = if name == "GetQuality" {
            Caller::Staff
        } else {
            Caller::Customer
        };
        let mut times = Vec::new();
        let mut refusal = None;
        for key in 0..40 {
            let ask = caller(name, kind);
            let start = Instant::now();
            let done = world.call_as(&ask, name, 100 + key, request.clone()).await;
            times.push(start.elapsed().as_millis());
            refusal = done.err().or(refusal);
        }
        times.sort_unstable();
        println!("LOAD {name}: p95 {} ms, refused {refusal:?}", times[37]);
    }
}
