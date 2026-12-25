// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rules that hold even against a program that was changed.

use crate::world::{World, art, id};

// Verifies: MKT-001, MKT-014, MKT-020.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_refuses_what_the_program_must_not_do() {
    let world = World::new().await;
    world.add_version("0a", 2, "testing", &art('b'));
    let app = id("mna", "0a");
    let version = |set: &str| {
        format!("UPDATE market.version SET {set} WHERE mini_app_id = '{app}' AND number = 2")
    };
    let reviewed = |first: &str, second: &str| {
        version(&format!(
            "state = 'approved', reviewer = '{first}', second_reviewer = '{second}',
             checklist = '{{security:pass,privacy:pass,texts:pass,prices:pass,\
             accessibility:pass,content:pass,performance:pass,age:pass}}'"
        ))
    };
    let (one, two) = (id("stf", "0m"), id("stf", "0n"));
    let refused = [
        reviewed(&one, &one),
        version("state = 'approved'"),
        version("state = 'live', rollout_share = 1000000"),
        version("artifact = 'x'"),
        format!(
            "INSERT INTO market.partner (id, party_id, state, contract_ref, dpa_ref,
             incident_contacts_ref, bank_account_ref, changed_by, cause_id)
             SELECT '{}', party_id, 'applied', 'a', 'b', 'c', 'd', changed_by, gen_random_uuid()
             FROM market.partner WHERE id = '{}'",
            id("ptn", "0z"),
            id("ptn", "0a")
        ),
        format!("DELETE FROM market.version WHERE mini_app_id = '{app}'"),
        "DELETE FROM market.partner".to_owned(),
        "DELETE FROM market.request".to_owned(),
    ];
    for statement in refused {
        assert!(world.as_module(&statement).is_err(), "{statement}");
    }
    // The same way of writing works where the rules allow it.
    world.as_module(&reviewed(&one, &two)).unwrap();
}
