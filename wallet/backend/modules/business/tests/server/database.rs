// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rules that hold even against a program that was changed.

use kit_contract::testing::{OTHER_PERSON, PERSON};

use crate::world::{World, id, uuid, waiting};

fn refused(done: Result<String, String>, code: &str) {
    let error = done.unwrap_err();
    assert!(error.contains(code), "{error}");
}

// Verifies: BUS-002, BUS-009.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_cannot_write_a_right_a_state_or_an_owner() {
    let world = World::pair().await;
    let account = id("biz", "a");
    let statements = [
        "UPDATE business.member SET administer = true".to_owned(),
        "UPDATE business.member SET rights = '[]'".to_owned(),
        "UPDATE business.member SET state = 'active'".to_owned(),
        "UPDATE business.account SET owner_ids = '{}'".to_owned(),
        "UPDATE business.account SET mode = 'single_owner'".to_owned(),
        "UPDATE business.account SET state = 'active'".to_owned(),
        "UPDATE business.change SET state = 'applied'".to_owned(),
        "DELETE FROM business.member".to_owned(),
        "DELETE FROM business.audit".to_owned(),
        "UPDATE business.audit SET actor = 'system'".to_owned(),
        "DELETE FROM business.request".to_owned(),
        format!(
            "INSERT INTO business.member (account_id, party_id, state, rights, administer,
             external, changed_by, cause_id) VALUES ('{account}', '{}', 'active', '[]', true,
             false, 'system', gen_random_uuid())",
            id("pty", "z")
        ),
    ];
    for statement in statements {
        refused(world.as_module(&statement), "42501");
    }
    // The module may not carry a change out past the functions that check it.
    refused(
        world.as_module("SELECT business.carry_out(c, NULL) FROM business.change c"),
        "42501",
    );
}

// Verifies: BUS-006, BUS-007.
#[tokio::test(flavor = "multi_thread")]
async fn the_functions_keep_the_rules_of_the_document() {
    let world = World::pair().await;
    let account = id("biz", "a");
    // One person of the staff is not two.
    let staff = id("stf", "a");
    refused(
        world.as_module(&format!(
            "SELECT business.reset_administrator('{account}', '{PERSON}', '{staff}',
             '{staff}', true, '[]', 604800)"
        )),
        "WC003",
    );
    refused(
        world.as_module(&format!(
            "SELECT business.set_status('{account}', false, '{staff}', '{staff}')"
        )),
        "WC003",
    );
    // A second person: the proposer's own approval carries nothing out.
    world.seed(&waiting(1, PERSON, &id("pty", "m")));
    let own = world
        .as_module(&format!(
            "SELECT business.decide_change('{account}', '{}', '{PERSON}', true, '{}')",
            uuid(1),
            "ab".repeat(32)
        ))
        .unwrap();
    assert!(own.contains("OWN"), "{own}");
    assert_eq!(world.one("SELECT state FROM business.change"), "waiting");
    // An outside accountant with a right to approve does not fit into the table, whoever writes.
    let outside = format!(
        "ALTER TABLE business.member DISABLE TRIGGER USER;
         UPDATE business.member SET external = true WHERE party_id = '{OTHER_PERSON}';"
    );
    let error = world.db.psql("postgres", &[&outside]).unwrap_err();
    assert!(error.contains("member_external"), "{error}");
}
