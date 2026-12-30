// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a taken-over program can do with the rights of the module.

use kit_contract::testing::PERSON;

use crate::world::{World, person};

/// Every function that a role of the module may run, and what the database holds against it.
const FUNCTIONS: &[&str] = &[
    "advance",        // moves only the cursor it was read from, under the current consent
    "begin_analysis", // never a record that ended
    "counted",        // reads with the rights of the caller
    "drop_forecasts", // bounded by the day of the database
    "end_analysis",   // only ends; a deletion is due within a day
    "erase",          // only an analysis that ended
    "hide_tip",       // only hides, under the consent of the row
    "hold",           // only a lock
    "is_category",    // reads nothing
    "rebuild",        // keeps the choices of the customer
    "take_key",       // only reads an answer
];

/// Every table that a role of the module may write, with the rights.
const TABLES: &[(&str, &str)] = &[
    ("budget", "IU"), // the guard: fixed identity, version only rises, one active per category and time
    ("budget_period", "IU"), // the guard: place and sent alerts stay; at most one period carried
    ("entry", "IU"),  // the guard: direction, kind, completed amount and the customer's choice stay
    ("forecast", "IU"), // consent; figures are the module's
    ("kit_deliveries", "IU"), // the kit's
    ("kit_inbox", "IU"), // the kit's
    ("kit_jobs", "DIU"), // the kit's
    ("kit_outbox", "DIU"), // the kit's
    ("kit_requests", "DIU"), // the kit's
    ("kit_subjects", "IU"), // the kit's
    ("part", "DIU"),  // consent; the parts give the withdrawal
    ("receiver_rule", "IU"), // consent; a known category
    ("recurring", "IU"), // the guard: drawn states, dismissed stays
    ("request", "I"), // consent; a kept answer never changes
    ("rule_version", "I"), // below 90% is refused
    ("score_view", "IU"), // the guard: the number of views
    ("tip", "I"),     // one in seven days; only `hide_tip` changes it
    ("warning", "I"), // one in seven days, two days ahead
];

const RUNS: &str = "SELECT coalesce(string_agg(DISTINCT p.proname, ',' ORDER BY p.proname), '')
    FROM pg_proc AS p JOIN pg_namespace AS n ON n.oid = p.pronamespace
    WHERE n.nspname = 'insight' AND p.prorettype <> 'trigger'::regtype
    AND (has_function_privilege('insight_write', p.oid, 'EXECUTE')
        OR has_function_privilege('insight_read', p.oid, 'EXECUTE'))";

const WRITES: &str = "SELECT coalesce(string_agg(c.relname || ':' || r.rights, ' '
    ORDER BY c.relname), '') FROM pg_class AS c
    JOIN pg_namespace AS n ON n.oid = c.relnamespace
    CROSS JOIN LATERAL (SELECT string_agg(left(x.name, 1), '' ORDER BY x.name) AS rights
        FROM unnest(ARRAY['DELETE', 'INSERT', 'TRUNCATE', 'UPDATE']) AS x (name)
        WHERE has_table_privilege('insight_write', c.oid, x.name)) AS r
    WHERE n.nspname = 'insight' AND c.relkind IN ('r', 'p', 'v') AND r.rights IS NOT NULL";

// Verifies: INS-001, INS-003.
#[tokio::test(flavor = "multi_thread")]
async fn every_right_of_the_roles_is_known() {
    let world = World::new().await;
    assert_eq!(world.one(RUNS), FUNCTIONS.join(","));
    let named: Vec<String> = TABLES.iter().map(|(t, r)| format!("{t}:{r}")).collect();
    assert_eq!(world.one(WRITES), named.join(" "));
}

fn refused(done: Result<String, String>, text: &str) {
    let said = done.unwrap_err();
    assert!(said.contains(text), "{text}: {said}");
}

// Verifies: INS-003, INS-030, INS-031, INS-046.
#[tokio::test(flavor = "multi_thread")]
async fn hostile_values_change_nothing_that_the_database_can_judge() {
    let world = World::new().await;
    world.synced(Vec::new()).await;
    world
        .ask("SetBudget", 1, crate::budgets::budget("total", 100))
        .await
        .unwrap();
    // A budget keeps its version, a period its place: no second alert for it.
    let version = |change: &str| {
        world.as_module(&format!(
            "SELECT insight.hold('{PERSON}', 0); UPDATE insight.budget SET etag = {change}"
        ))
    };
    // A version that is still a number above zero, but below the one the customer read.
    version("etag + 1").unwrap();
    refused(version("etag - 1"), "a budget does not change in this way");
    for set in [
        "start_date = start_date - 40",
        "budget_id = gen_random_uuid()",
    ] {
        refused(
            world.as_module(&format!("UPDATE insight.budget_period SET {set}")),
            "a period stays the period it is",
        );
    }
    // An invented day deletes no young forecast.
    world.one(
        "ALTER TABLE insight.forecast DISABLE TRIGGER USER;
         INSERT INTO insight.forecast (party_id, account_id, made_on, consent_no, currency,
             made_at, incomplete, expected, low, high, cause_id)
         SELECT 'pty_01jv000000e00800000000000a', 'wal_01jv000000e00800000000000a',
             current_date - 10, 0, 'XAF', '2026-12-01T00:00:00.000Z', false,
             z, z, z, gen_random_uuid()
         FROM (SELECT array_fill(0::bigint, ARRAY[30]) AS z) AS x;
         ALTER TABLE insight.forecast ENABLE TRIGGER USER",
    );
    world
        .as_module(&format!(
            "SELECT insight.drop_forecasts('{PERSON}', '9999-01-01')"
        ))
        .unwrap();
    assert_eq!(world.one("SELECT count(*) FROM insight.forecast"), "1");
    // Null, another number, a state out of order, a second end.
    for (call, answer) in [
        ("insight.hold(NULL, NULL)".to_owned(), "f"),
        (
            format!("insight.hold('{PERSON}', 9223372036854775807)"),
            "f",
        ),
        (format!("insight.rebuild('{PERSON}', -1)"), "f"),
        (
            format!("insight.advance('{PERSON}', 1, NULL, 'x', true)"),
            "f",
        ),
        (format!("insight.erase('{PERSON}')"), "f"),
        ("insight.end_analysis(NULL, NULL, 1)".to_owned(), "f"),
    ] {
        assert_eq!(world.one(&format!("SELECT {call}")), answer, "{call}");
    }
    for within in ["0", "-1", "86401", "2147483647"] {
        refused(
            world.as_module(&format!(
                "SELECT insight.end_analysis('{PERSON}', NULL, {within})"
            )),
            "a deletion is due within a day",
        );
    }
    refused(
        world.as_module(&format!(
            "SELECT insight.end_analysis('{PERSON}', NULL, NULL)"
        )),
        "violates check constraint",
    );
    let mut context = world.context();
    world
        .module
        .consent_ended(&mut context, person(), None)
        .await
        .unwrap();
    refused(
        world.as_module(&format!("SELECT insight.begin_analysis('{PERSON}', NULL)")),
        "violates check constraint",
    );
}
