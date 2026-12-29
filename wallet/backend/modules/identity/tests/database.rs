// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the database of the sign-in refuses, asked with the rights of the module itself.

#![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]

use kit_testdb::TestDb;

const PARTY: &str = "00000000-0000-0000-0000-00000000000a";
const DEVICE: &str = "00000000-0000-0000-0000-00000000000d";
const SESSION: &str = "00000000-0000-0000-0000-000000000001";
const OTHER: &str = "00000000-0000-0000-0000-000000000002";
const KEY: &str = "kkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkkk";

/// One transaction of the module, with a cause.
fn run(db: &TestDb, statements: &str) -> Result<String, String> {
    let cause = "SELECT kit.open_cause('test', sha256('a'), 'identity.StartSignIn', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let role = "SET LOCAL ROLE identity_write";
    db.psql("identity", &["BEGIN", cause, role, statements, "COMMIT"])
}

fn done(db: &TestDb, statements: &str) {
    run(db, statements).unwrap();
}

/// The database itself says no.
fn refused(db: &TestDb, statements: &str) {
    let answer = run(db, statements).unwrap_err();
    let codes = ["WC003", "23514", "23505", "42501"];
    assert!(
        codes.iter().any(|c| answer.contains(c)),
        "{statements}: {answer}"
    );
}

fn starting(id: &str) -> String {
    format!(
        "INSERT INTO identity.session (id, channel, path, expires_at)
         VALUES ('{id}', 'app', 'known_device', now() + interval '30 minutes')"
    )
}

fn activate(id: &str, key: &str, evidence: &str) -> String {
    format!(
        "UPDATE identity.session SET state = 'active', party_id = '{PARTY}',
         device_id = '{DEVICE}', key = '{key}', way = 'device', signed_in_at = now(),
         sign_in_evidence = {evidence}, expires_at = now() + interval '30 days'
         WHERE id = '{id}'"
    )
}

fn trust() -> String {
    format!(
        "UPDATE identity.device SET state = 'trusted', trusted_at = now(),
         trust_basis = '{{branch,pin}}' WHERE id = '{DEVICE}'"
    )
}

/// A person with a registered phone and its key, not yet trusted.
async fn registered() -> TestDb {
    let db = TestDb::new(identity::MIGRATIONS).await;
    done(
        &db,
        &format!("INSERT INTO identity.access (party_id) VALUES ('{PARTY}')"),
    );
    done(
        &db,
        &format!("INSERT INTO identity.device (id, party_id) VALUES ('{DEVICE}', '{PARTY}')"),
    );
    done(
        &db,
        &format!(
            "INSERT INTO identity.device_key
             (thumbprint, public_key, kind, device_id, party_id, hardware_proof)
             VALUES ('{KEY}', decode(repeat('04', 65), 'hex'), 'phone', '{DEVICE}', '{PARTY}',
             'proof')"
        ),
    );
    db
}

async fn signed_in() -> TestDb {
    let db = registered().await;
    done(
        &db,
        "UPDATE identity.device_key SET enrolment = 'enrolment'",
    );
    done(&db, &trust());
    done(&db, &starting(SESSION));
    done(&db, &activate(SESSION, KEY, "'evidence-1'"));
    db
}

fn state(db: &TestDb) -> String {
    db.ask(&format!(
        "SELECT state || ':' || coalesce(end_reason, '') FROM identity.session
         WHERE id = '{SESSION}'"
    ))
}

// Verifies: IDN-026, IDN-058.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_needs_a_trusted_phone_its_key_and_the_evidence() {
    let db = registered().await;
    refused(&db, &trust());
    done(&db, &starting(SESSION));
    refused(&db, &activate(SESSION, KEY, "'evidence-1'"));
    done(
        &db,
        "UPDATE identity.device_key SET enrolment = 'enrolment'",
    );
    done(&db, &trust());
    refused(&db, &activate(SESSION, KEY, "NULL"));
    refused(&db, &activate(SESSION, &"x".repeat(43), "'evidence-1'"));
    done(&db, &activate(SESSION, KEY, "'evidence-1'"));
    done(&db, &starting(OTHER));
    refused(&db, &activate(OTHER, KEY, "'evidence-1'"));
}

// Verifies: IDN-056, IDN-054.
#[tokio::test(flavor = "multi_thread")]
async fn a_block_ends_every_session_and_lets_none_begin() {
    let db = signed_in().await;
    done(&db, &starting(OTHER));
    done(
        &db,
        "UPDATE identity.access SET state = 'blocked', blocked_by = 'customer'",
    );
    assert_eq!(state(&db), "ended:blocked");
    let told = db.ask("SELECT string_agg(kind, ',' ORDER BY kind) FROM identity.ended");
    assert_eq!(told, "person,session");
    refused(&db, &activate(OTHER, KEY, "'evidence-2'"));
}

// Verifies: IDN-057, IDN-055.
#[tokio::test(flavor = "multi_thread")]
async fn a_token_is_the_next_one_of_an_active_session_only() {
    let db = signed_in().await;
    let next = "UPDATE identity.session SET token_no = token_no + 1, last_token_at = now()";
    done(&db, next);
    refused(&db, "UPDATE identity.session SET token_no = 0");
    refused(&db, "UPDATE identity.session SET token_no = token_no + 2");
    refused(
        &db,
        "UPDATE identity.session SET expires_at = expires_at + interval '1 day'",
    );
    refused(
        &db,
        &format!("UPDATE identity.session SET key = '{}'", "x".repeat(43)),
    );
    done(
        &db,
        "UPDATE identity.session SET state = 'locked', locked_at = now()",
    );
    refused(&db, next);
    done(
        &db,
        "UPDATE identity.session SET state = 'ended', end_reason = 'signed_out', ended_at = now()",
    );
    refused(&db, "UPDATE identity.session SET state = 'active'");
    refused(&db, next);
    refused(&db, "DELETE FROM identity.session");
}

// Verifies: IDN-021, IDN-027.
#[tokio::test(flavor = "multi_thread")]
async fn an_ended_or_refused_key_takes_its_sessions() {
    let db = signed_in().await;
    done(
        &db,
        "UPDATE identity.device_key SET guard_state = 'refused'",
    );
    assert_eq!(state(&db), "ended:device_removed");
    assert_eq!(db.ask("SELECT state FROM identity.device"), "removed");
    assert_eq!(
        db.ask("SELECT end_reason FROM identity.device_key"),
        "device_removed"
    );
    refused(
        &db,
        "UPDATE identity.device SET state = 'trusted', removed_at = NULL",
    );
    refused(
        &db,
        "UPDATE identity.device_key SET ended_at = NULL, end_reason = NULL",
    );
}

// Verifies: IDN-032.
#[tokio::test(flavor = "multi_thread")]
async fn a_proof_counts_once_and_only_while_the_sign_in_waits() {
    let db = registered().await;
    done(&db, &starting(SESSION));
    done(&db, &starting(OTHER));
    let proof = |session: &str, seed: &str| {
        format!(
            "INSERT INTO identity.session_proof (proof_hash, session_id, kind, passed)
             VALUES (sha256('{seed}'), '{session}', 'old_phone', true)"
        )
    };
    done(&db, &proof(SESSION, "one"));
    refused(&db, &proof(SESSION, "one"));
    refused(&db, &proof(OTHER, "one"));
    done(
        &db,
        "UPDATE identity.session SET state = 'ended', end_reason = 'failed', ended_at = now()",
    );
    refused(&db, &proof(OTHER, "two"));
    refused(&db, "DELETE FROM identity.session_proof");
}

// Verifies: IDN-022.
#[tokio::test(flavor = "multi_thread")]
async fn a_code_has_few_tries_one_use_and_a_short_life() {
    let db = registered().await;
    done(&db, &starting(SESSION));
    let code = |purpose: &str, life: &str| {
        format!(
            "INSERT INTO identity.sms_code
             (session_id, purpose, number_hash, code_hash, max_tries, made_at, expires_at)
             VALUES ('{SESSION}', '{purpose}', sha256('n'), sha256('c'), 3,
             now() + interval '1 day', now() + interval '{life}')"
        )
    };
    refused(&db, &code("sign_in", "11 minutes"));
    done(&db, &code("sign_in", "5 minutes"));
    refused(&db, &code("sign_in", "5 minutes"));
    let try_it = "UPDATE identity.sms_code SET tries = tries + 1";
    for _ in 0..3 {
        done(&db, try_it);
    }
    refused(&db, try_it);
    refused(&db, "UPDATE identity.sms_code SET tries = 0");
    done(&db, "UPDATE identity.sms_code SET voided_at = now()");
    done(&db, &code("sign_in", "5 minutes"));
    let live = "WHERE voided_at IS NULL";
    done(&db, &format!("{try_it}, used_at = now() {live}"));
    refused(&db, &format!("{try_it} {live}"));
}

// Verifies: IDN-022.
#[tokio::test(flavor = "multi_thread")]
async fn a_count_of_attempts_only_grows() {
    let db = TestDb::new(identity::MIGRATIONS).await;
    done(
        &db,
        "INSERT INTO identity.attempt (kind, key_hash, window_at, count)
         VALUES ('address', sha256('a'), date_trunc('hour', now()), 5)",
    );
    refused(&db, "UPDATE identity.attempt SET count = 1");
    refused(&db, "DELETE FROM identity.attempt");
}

// Verifies: IDN-120.
#[tokio::test]
async fn a_pair_of_phone_and_number_stands_for_its_hour() {
    let db = TestDb::new(identity::MIGRATIONS).await;
    let add = |ago: &str| {
        format!(
            "INSERT INTO identity.attempt_pair (phone_hash, number_hash, window_at)
             VALUES (sha256('p'), sha256('n'), now() - interval '{ago}')"
        )
    };
    done(&db, &add("0 minutes"));
    refused(&db, "DELETE FROM identity.attempt_pair");
    refused(
        &db,
        "UPDATE identity.attempt_pair SET number_hash = sha256('o')",
    );
    done(&db, &add("2 hours"));
    done(
        &db,
        "DELETE FROM identity.attempt_pair WHERE window_at < now() - interval '90 minutes'",
    );
}

// Verifies: IDN-102.
#[tokio::test]
async fn a_held_step_is_released_by_two_once_and_in_time() {
    let db = registered().await;
    done(
        &db,
        &format!(
            "INSERT INTO identity.held_item (id, party_id, kind, subject, expires_at)
             VALUES ('{SESSION}', '{PARTY}', 'change', sha256('s'), now() + interval '1 hour'),
             ('{OTHER}', '{PARTY}', 'phone', sha256('t'), now() - interval '1 hour')"
        ),
    );
    let use_of = |id: &str| format!("INSERT INTO identity.held_use (item_id) VALUES ('{id}')");
    let decided = |id: &str, second: &str, allowed: bool| {
        format!(
            "INSERT INTO identity.held_decision
             (item_id, decider, second, allowed, evidence, until)
             VALUES ('{id}', '{PARTY}', '{second}', {allowed}, 'e', now() + interval '1 hour')"
        )
    };
    refused(&db, &use_of(SESSION));
    refused(&db, &decided(SESSION, PARTY, true));
    refused(&db, &decided(OTHER, DEVICE, true));
    done(&db, &decided(SESSION, DEVICE, true));
    refused(&db, &decided(SESSION, DEVICE, false));
    refused(&db, "UPDATE identity.held_decision SET allowed = false");
    done(&db, &use_of(SESSION));
    refused(&db, &use_of(SESSION));
    refused(&db, "DELETE FROM identity.held_use");
}
