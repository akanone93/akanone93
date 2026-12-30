// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the database itself refuses, asked as the role of the module.

use kit_contract::Code;

use crate::world::World;

const CAUSE: &str = "SELECT kit.open_cause('by-hand', sha256('a'), 'staff.SuspendPerson', \
                     '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
const PERSON: &str = "00000000-0000-7000-8000-000000000001";

fn write(world: &World, statement: &str) -> Result<String, String> {
    let role = "SET LOCAL ROLE staff_write";
    world
        .db
        .psql("staff", &["BEGIN", CAUSE, role, statement, "COMMIT"])
}

/// What only the owner of the schema can do, as the functions of later operations will.
fn arrange(world: &World, statement: &str) {
    world
        .db
        .psql("postgres", &["BEGIN", CAUSE, statement, "COMMIT"])
        .unwrap();
}

fn person(state: &str) -> String {
    format!(
        "INSERT INTO staff.person (id, name_sealed, work_email_sealed, work_phone_sealed, \
         unit, place, person_group, directory_ref, party_id, state, invited_by, invited_with) VALUES ('{PERSON}', '\\x01', '\\x01', '\\x01', 'u', 'p', \
         'cell', NULL, NULL, '{state}', gen_random_uuid(), gen_random_uuid())"
    )
}

fn key(n: u8) -> String {
    format!(
        "INSERT INTO staff.credential (id, person_id, credential_id, public_key, thumbprint, model, \
         kind, state, approved_by) VALUES ('00000000-0000-7000-8000-00000000001{n}', \
         '{PERSON}', '\\x0{n}', decode(repeat('0{n}', 65), 'hex'), sha256('{n}'), 'm', 'security_key', \
         'active', gen_random_uuid())"
    )
}

fn session(n: u8, life: &str) -> String {
    format!(
        "INSERT INTO staff.session (id, person_id, credential_id, browser_key, network, started_at, \
         last_seen_at, ends_at, ended_at) VALUES ('00000000-0000-7000-8000-00000000002{n}', '{PERSON}', \
         '00000000-0000-7000-8000-000000000011', sha256('k'), 'unknown', now(), now(), \
         now() + interval '{life}', NULL)"
    )
}

fn state(to: &str) -> String {
    format!("UPDATE staff.person SET state = '{to}' WHERE id = '{PERSON}'")
}

const OPEN: &str = "SELECT count(*) FROM staff.session WHERE ended_at IS NULL";

// Verifies: STF-010, STF-011.
#[tokio::test]
async fn the_role_of_the_module_writes_no_key_and_activates_nobody_without_two() {
    let world = World::new().await;
    let refused = write(&world, &person("active")).unwrap_err();
    assert!(refused.contains("begins invited"), "{refused}");
    write(&world, &person("invited")).unwrap();
    for statement in [
        key(1),
        "UPDATE staff.credential SET state = 'ended'".to_owned(),
    ] {
        let refused = write(&world, &statement).unwrap_err();
        assert!(refused.contains("42501"), "{refused}");
    }
    arrange(&world, &key(1));
    let refused = write(&world, &state("active")).unwrap_err();
    assert!(refused.contains("two keys"), "{refused}");
    arrange(&world, &key(2));
    write(&world, &state("active")).unwrap();
}

// Verifies: STF-002, STF-003.
#[tokio::test]
async fn a_suspended_person_keeps_no_session_and_gets_none() {
    let world = World::new().await;
    write(&world, &person("invited")).unwrap();
    arrange(&world, &key(1));
    arrange(&world, &key(2));
    let refused = write(&world, &session(1, "1 hour")).unwrap_err();
    assert!(refused.contains("no session without"), "{refused}");
    write(&world, &state("active")).unwrap();
    let refused = write(&world, &session(1, "13 hours")).unwrap_err();
    assert!(refused.contains("23514"), "{refused}");
    write(&world, &session(1, "12 hours")).unwrap();
    write(&world, &state("suspended")).unwrap();
    assert_eq!(world.db.ask(OPEN), "0");
    for statement in [
        session(2, "1 hour"),
        "UPDATE staff.session SET ended_at = NULL".to_owned(),
    ] {
        write(&world, &statement).unwrap_err();
    }
    assert_eq!(world.db.ask(OPEN), "0");
}

// Verifies: STF-012, STF-014.
#[tokio::test]
async fn leaving_is_final_ends_the_keys_and_the_group_never_changes() {
    let world = World::new().await;
    write(&world, &person("invited")).unwrap();
    let group = "UPDATE staff.person SET person_group = 'guard'";
    write(&world, group).unwrap_err();
    arrange(&world, &key(1));
    write(&world, &state("left")).unwrap();
    let active = "SELECT count(*) FROM staff.credential WHERE state = 'active'";
    assert_eq!(world.db.ask(active), "0");
    let refused = write(&world, &state("active")).unwrap_err();
    assert!(refused.contains("cannot change"), "{refused}");
}

// Verifies: STF-003, STF-005, STF-010.
#[tokio::test]
async fn the_database_holds_the_widest_limits() {
    let world = World::new().await;
    write(&world, &person("invited")).unwrap();
    arrange(&world, &key(1));
    arrange(&world, &key(2));
    write(&world, &state("active")).unwrap();
    for n in 1..=5 {
        write(&world, &session(n, "1 hour")).unwrap();
    }
    let refused = write(&world, &session(6, "1 hour")).unwrap_err();
    assert!(refused.contains("too many sessions"), "{refused}");
    write(
        &world,
        "INSERT INTO staff.setting (number, body) VALUES (5, '')",
    )
    .unwrap();
    let older = "INSERT INTO staff.setting (number, body) VALUES (4, '')";
    let refused = write(&world, older).unwrap_err();
    assert!(refused.contains("never returns"), "{refused}");
    // Its own inviter, and a function that adds a key for the person who approves it.
    let own = format!(
        "SELECT staff.add_key('{PERSON}', '{PERSON}', gen_random_uuid(), '\\x09', \
         decode(repeat('09', 65), 'hex'), sha256('9'), 'm', 'security_key')"
    );
    assert!(write(&world, &own).unwrap().contains("signers"));
}

// Verifies: STF-021, STF-050.
#[tokio::test]
async fn two_different_contents_never_give_one_signed_text() {
    let world = World::new().await;
    let role = |rights: &str| format!("SELECT staff.role_text('r', {rights})");
    let assignment = |units: &str, places: &str| {
        format!(
            "SELECT staff.assignment_text('{PERSON}', 'r', {units}, {places}, NULL, NULL, \
             '2026-01-01', '2026-02-01')"
        )
    };
    let client = |addresses: &str| {
        format!("SELECT staff.client_text('{PERSON}', 'n', {addresses}, '{{cell}}', '\\x01')")
    };
    let pairs = [
        (role("ARRAY['a,b']"), role("ARRAY['a','b']")),
        (
            assignment("ARRAY['a,b']", "'{}'"),
            assignment("ARRAY['a','b']", "'{}'"),
        ),
        (
            assignment("ARRAY['a']", "'{}'"),
            assignment("'{}'", "ARRAY['a']"),
        ),
        (client("ARRAY['a b']"), client("ARRAY['a','b']")),
    ];
    for (one, other) in pairs {
        assert_ne!(world.db.ask(&one), world.db.ask(&other), "{one}");
    }
    for statement in [
        role("ARRAY[E'a\\nb']"),
        assignment("ARRAY[E'a\\tb']", "'{}'"),
        assignment("'{}'", "ARRAY[E'a\\x7f']"),
        client("ARRAY[E'a\\rb']"),
    ] {
        let refused = write(&world, &statement).unwrap_err();
        assert!(refused.contains("WC003"), "{refused}");
        assert!(refused.contains("a control character"), "{refused}");
    }
}

const CLIENT: &str = "00000000-0000-7000-8000-000000000031";
const SESSION: &str = "00000000-0000-7000-8000-000000000021";
const VERIFIER: &str = "0123456789012345678901234567890123456789abc";

fn issue(address: &str, method: &str) -> String {
    format!(
        "SELECT coalesce(staff.oidc_issue('{SESSION}', '{CLIENT}', '{address}', \
         sha256('{VERIFIER}'), '{method}', 'nonce-0123456789ab'), 'none')"
    )
}

fn redeem(code: &str, client: &str, address: &str, verifier: &str) -> String {
    format!(
        "SELECT count(*) FROM staff.oidc_redeem('{code}', '{client}', '{address}', '{verifier}')"
    )
}

fn last_line(text: &str) -> String {
    let lines = text.lines().map(str::trim);
    let mut found = lines.filter(|l| l.len() == 64 || matches!(*l, "0" | "1" | "none"));
    found.next_back().unwrap_or_default().to_owned()
}

// Verifies: STF-050.
#[tokio::test]
async fn a_code_of_the_provider_works_once_for_its_client_address_and_verifier() {
    let world = World::new().await;
    write(&world, &person("invited")).unwrap();
    arrange(&world, &key(1));
    arrange(&world, &key(2));
    write(&world, &state("active")).unwrap();
    arrange(&world, &session(1, "1 hour"));
    let address = "https://studio.example/back";
    arrange(
        &world,
        &format!(
            "INSERT INTO staff.client (id, name, redirect_addresses, groups, public_key, \
             change_id) VALUES ('{CLIENT}', 'studio', ARRAY['{address}'], ARRAY['cell'], \
             decode(repeat('04', 65), 'hex'), gen_random_uuid())"
        ),
    );
    let ask = |statement: String| last_line(&write(&world, &statement).unwrap());
    assert_eq!(ask(issue("https://studio.example/back/", "S256")), "none");
    assert_eq!(ask(issue(address, "plain")), "none");
    let new = || ask(issue(address, "S256"));
    let code = new();
    assert_eq!(code.len(), 64);
    assert_eq!(ask(redeem(&code, CLIENT, address, VERIFIER)), "1");
    assert_eq!(ask(redeem(&code, CLIENT, address, VERIFIER)), "0");
    let other = "00000000-0000-7000-8000-000000000032";
    let wrong = "x123456789012345678901234567890123456789abc";
    for (client, at, verifier) in [
        (other, address, VERIFIER),
        (CLIENT, "https://studio.example/other", VERIFIER),
        (CLIENT, address, wrong),
        (CLIENT, address, ""),
    ] {
        let code = new();
        assert_eq!(ask(redeem(&code, client, at, verifier)), "0");
        assert_eq!(
            ask(redeem(&code, CLIENT, address, VERIFIER)),
            "0",
            "used up"
        );
    }
    let refused = write(&world, "UPDATE staff.oidc_code SET used_at = NULL").unwrap_err();
    assert!(refused.contains("42501"), "{refused}");
    let held = new();
    write(&world, &state("suspended")).unwrap();
    assert_eq!(ask(redeem(&held, CLIENT, address, VERIFIER)), "0");
    assert_eq!(new(), "none");
}

// Verifies: OPS-002, STF-022, STF-026.
#[tokio::test]
async fn every_delivered_role_holds_known_rights_of_one_group_without_a_conflict() {
    let world = World::new().await;
    let roles = staff::delivered_roles().unwrap();
    assert!(roles.len() >= 20, "{}", roles.len());
    for (role, rights) in &roles {
        assert!((1..=100).contains(&rights.len()), "{}", role.as_str());
        let names: Vec<String> = rights.iter().map(|r| format!("'{}'", r.as_str())).collect();
        let list = names.join(",");
        let known = world.db.ask(&format!(
            "SELECT count(*) FROM staff.known_right WHERE name IN ({list})"
        ));
        assert_eq!(known, rights.len().to_string(), "{}", role.as_str());
        let conflicts = world.db.ask(&format!(
            "SELECT count(*) FROM staff.conflict WHERE first IN ({list}) AND second IN ({list})"
        ));
        assert_eq!(conflicts, "0", "{}", role.as_str());
    }
    let admin = roles.iter().find(|(r, _)| r.as_str() == "access_admin");
    let admin = admin.unwrap().1.iter();
    assert!(
        admin
            .map(Code::as_str)
            .all(|r| r.starts_with("wallet.staff."))
    );
}
