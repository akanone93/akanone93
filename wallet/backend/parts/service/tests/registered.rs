// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `onboarding` as a running program: its job carries applications on with the answers of
//! `parties` and `risk`, and a proof that is missing is never taken for passed.

#![allow(
    unreachable_pub,
    dead_code,
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::format_collect,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::similar_names,
    reason = "a test of a whole program may stop"
)]

mod harness;
#[path = "harness/neighbour.rs"]
mod neighbour;
#[path = "../../people/tests/harness/watch.rs"]
mod watch;

use std::time::Duration;

use aws_lc_rs::aead::{AES_256_GCM, Aad, RandomizedNonceKey};
use harness::{CAUSE, HOUSE, Installation};
use kit_contract::{Module, Value};
use kit_ids::ApplicationId;
use kit_testdb::TestDb;
use neighbour::Neighbour;
use serde_json::json;

const RAISED: &str = "pty_01jv000000e00800000000000a";
const UNPROVEN: &str = "pty_01jv000000e00800000000000b";
const AGREED: &str = "pty_01jv000000e00800000000000c";
const OUTDATED: &str = "pty_01jv000000e00800000000000d";

/// `parties`: two persons who are customers of the first level.
fn people(operation: &str, request: &Value) -> Value {
    let party = request["partyId"].as_str().unwrap();
    match operation {
        "GetMasked" => json!({"party": {"partyId": party, "kind": "PARTY_KIND_PERSON",
            "state": "PARTY_STATE_ACTIVE", "level": "PARTY_LEVEL_LEVEL1"}}),
        "SetLevel" => json!({"partyId": party, "level": request["level"]}),
        other => panic!("{other}"),
    }
}

/// `consent`: records what it is told.
fn agreed(operation: &str, request: &Value) -> Value {
    assert_eq!(operation, "Give");
    json!({"record": {"id": "cns_01jv000000e00800000000000a", "partyId": request["partyId"],
        "givenBy": request["partyId"], "kind": "CONSENT_KIND_ACCEPTANCE",
        "purpose": request["purpose"], "textId": request["textId"],
        "textVersion": request["textVersion"], "language": request["language"],
        "method": request["method"], "channel": "api", "scope": [],
        "givenAt": "2026-01-01T00:00:00.000Z", "state": "CONSENT_STATE_GIVEN"}})
}

/// What the applicant wrote in a step, sealed as the module does it with the key of its file.
fn sealed(last: u8, step: &str, data: &Value) -> String {
    let mut id = [0_u8; 16];
    (id[6], id[8], id[15]) = (0x70, 0x80, last);
    let id = ApplicationId::from_bytes(id).unwrap();
    let key = RandomizedNonceKey::new(&AES_256_GCM, &[7; 32]).unwrap();
    let mut text = data.to_string().into_bytes();
    let bound = format!("step:{id}:{step}");
    let aad = Aad::from(bound.as_bytes());
    let nonce = key.seal_in_place_append_tag(aad, &mut text).unwrap();
    let all = nonce.as_ref().iter().chain(&text);
    all.map(|byte| format!("{byte:02x}")).collect()
}

/// An approved new customer with an own phone and a PIN, who accepted this version.
fn welcomed(db: &TestDb, last: u8, party: &str, version: &str) {
    applied(db, last, party, "new_customer", "approved", "'clear'");
    let id = format!("00000000-0000-7000-8000-0000000000{last:02x}");
    let ready = format!(
        "UPDATE onboarding.application SET pin_set = true, device_registered = true \
         WHERE id = '{id}'"
    );
    let step = |code: &str, data: &Value| {
        let data = sealed(last, code, data);
        format!(
            "INSERT INTO onboarding.step (cause_id, application_id, code, status, data, done_at) \
             VALUES (kit.current_cause(), '{id}', '{code}', 'done', '\\x{data}', \
             clock_timestamp())"
        )
    };
    let language = step("language", &json!({"language": "en"}));
    let terms = step("terms", &json!({"termsVersion": version}));
    let still = "SET LOCAL session_replication_role = replica";
    let all = ["BEGIN", CAUSE, still, &ready, &language, &terms, "COMMIT"];
    db.psql("postgres", &all).unwrap();
}

/// `risk`: nothing on the lists, and a rating that somebody still has to accept.
fn lists(operation: &str, request: &Value) -> Value {
    match operation {
        "Screen" => json!({"screeningId": "00000000-0000-7000-8000-00000000000a",
            "result": "RISK_SCREENING_RESULT_CLEAR"}),
        "GetPartyRating" => json!({"rating": {"partyId": request["partyId"],
            "rating": "RISK_RATING_LOW", "state": "RISK_RATING_STATE_AWAITING_ACCEPTANCE",
            "reviewDate": "2027-01-01", "setBy": "RISK_RATING_SET_BY_RULES", "points": 1}}),
        other => panic!("{other}"),
    }
}

async fn database() -> TestDb {
    let kit = [
        kit_request::PASS_MIGRATION,
        kit_record::RECORD_MIGRATION,
        kit_request::COPIES_MIGRATION,
        kit_program::applied::APPLIED_MIGRATION,
    ];
    let own = onboarding::MIGRATIONS.iter().copied();
    let all: Vec<_> = kit.into_iter().chain(own).collect();
    let db = TestDb::new(&all).await;
    let limit = "SELECT kit.set_record_limit('onboarding', 1000, 2000)";
    db.psql("postgres", &["BEGIN", CAUSE, limit, "COMMIT"])
        .unwrap();
    db
}

/// Puts an application where the applicant has done everything that is asked of them.
fn applied(db: &TestDb, last: u8, party: &str, kind: &str, state: &str, screening: &str) {
    let row = format!(
        "INSERT INTO onboarding.application (cause_id, id, kind, party_id, country, target_level, \
         journey_code, journey_version, state, channel, screening, expires_at) \
         VALUES (kit.current_cause(), '00000000-0000-7000-8000-0000000000{last:02x}', '{kind}', \
         '{party}', 'XT', 'level2', 'a', 1, '{state}', 'app', {screening}, \
         clock_timestamp() + interval '1 day')"
    );
    // The way to this state is tested in the module; here it is only stood in it.
    let still = "SET LOCAL session_replication_role = replica";
    db.psql("postgres", &["BEGIN", CAUSE, still, &row, "COMMIT"])
        .unwrap();
}

async fn until(what: &str, installation: &Installation, yes: impl Fn() -> bool) {
    for _ in 0..400 {
        if yes() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let log = std::fs::read_to_string(installation.folder.join("log")).unwrap();
    panic!("never: {what}\n{log}");
}

// Verifies: CNS-003, ONB-017, ONB-042, ONB-033, ONB-035, ARC-088, ARC-105.
#[tokio::test(flavor = "multi_thread")]
async fn an_approved_level_is_set_and_nobody_passes_without_a_proof() {
    let db = database().await;
    let binary = env!("CARGO_BIN_EXE_service");
    let own = Installation::new(&db, Module::Onboarding, binary, HOUSE).await;
    let at = (&*own.folder, &own.authority);
    let parties = (
        Module::Parties,
        "wallet.v1.PartyService",
        parties::OPERATIONS,
    );
    let parties = Neighbour::new(at, parties, people).await;
    let risk = (Module::Risk, "wallet.v1.RiskService", risk::OPERATIONS);
    let risk = Neighbour::new(at, risk, lists).await;
    let consent = (
        Module::Consent,
        "wallet.v1.ConsentService",
        consent::OPERATIONS,
    );
    let consent = Neighbour::new(at, consent, agreed).await;
    let texts = json!([{"language": "en", "sha256": "ab".repeat(32)}]);
    let terms = json!({"purpose": "terms", "versions": [
        {"version": "1", "from": "2026-01-01", "mode": "notice", "texts": texts},
        {"version": "2", "from": "2026-02-01", "mode": "notice", "texts": texts}]});
    let terms = terms.to_string();
    own.configured
        .release_with("", &[("terms", "general", &terms)]);
    let (_watch, orders, key) = watch::serve(&db, &own.folder.join("watch"), &own.authority);
    std::fs::write(own.folder.join("keys/watch"), key).unwrap();
    let conf = own.folder.join("service.conf");
    let more = format!(
        "watch.address = {orders}\nparties.address = {}\nrisk.address = {}\nconsent.address = {}\n",
        parties.address, risk.address, consent.address,
    );
    let before = std::fs::read_to_string(&conf).unwrap();
    std::fs::write(&conf, before + &more).unwrap();
    let journey = "INSERT INTO onboarding.journey (cause_id, code, version, country, kind, \
        target_level, steps, effective_from, created_by) VALUES (kit.current_cause(), 'a', 1, \
        'XT', 'upgrade', 'level2', '[{\"code\":\"phone\"},{\"code\":\"register\"}]', \
        '2026-01-01', 'stf_1')";
    db.psql("postgres", &["BEGIN", CAUSE, journey, "COMMIT"])
        .unwrap();
    applied(&db, 1, RAISED, "upgrade", "approved", "'clear'");
    applied(&db, 2, UNPROVEN, "new_customer", "checking", "NULL");
    welcomed(&db, 3, AGREED, "2");
    welcomed(&db, 4, OUTDATED, "1");
    let _child = own.start();

    let state = |last: u8| {
        db.ask(&format!(
            "SELECT state FROM onboarding.application \
             WHERE id = '00000000-0000-7000-8000-0000000000{last:02x}'"
        ))
    };
    until("the level", &own, || state(1) == "completed").await;
    let set = parties.asked("SetLevel");
    let raised = set.iter().find(|one| one["partyId"] == RAISED).unwrap();
    assert_eq!(raised["level"], "PARTY_LEVEL_LEVEL2");

    // No register has answered: the lists alone approve nobody, and two persons decide where
    // the rating is not settled.
    until("the review", &own, || state(2) == "review").await;
    let asked = risk.asked("Screen");
    assert_eq!(asked[0]["partyId"], UNPROVEN);
    assert_eq!(asked[0]["cause"], "RISK_SCREENING_CAUSE_REGISTRATION");
    let two = "SELECT two_person FROM onboarding.application WHERE state = 'review'";
    assert_eq!(db.ask(two), "t");
    let set = parties.asked("SetLevel");
    assert!(set.iter().all(|one| one["partyId"] != UNPROVEN));

    // The terms are recorded in the version and the language of the applicant. Who accepted a
    // version that is no longer in force is no customer, and without a wallet nobody is.
    until("the terms", &own, || !consent.asked("Give").is_empty()).await;
    let given = consent.asked("Give");
    assert!(given.iter().all(|one| one["partyId"] == AGREED));
    assert_eq!(given[0]["textVersion"], "2");
    assert_eq!(given[0]["textId"], "general");
    assert_eq!(given[0]["language"], "en");
    assert_eq!((state(3), state(4)), ("approved".into(), "approved".into()));
}
