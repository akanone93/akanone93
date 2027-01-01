// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! An emergency stop at the running program: its steps reach the modules that carry them out,
//! also after a restart, and nothing counts as done without an answer that says so.

#![allow(
    unreachable_pub,
    dead_code,
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::format_collect,
    clippy::similar_names,
    clippy::too_many_lines,
    reason = "a test of a whole program may stop"
)]

mod harness;
#[path = "harness/neighbour.rs"]
mod neighbour;
#[path = "../../people/tests/harness/watch.rs"]
mod watch;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use harness::{CAUSE, HOUSE, Installation};
use kit_contract::Module;
use kit_ids::{PartyId, SessionId};
use kit_testdb::TestDb;
use neighbour::Neighbour;
use serde_json::json;

const PERSON: &str = "pty_01jv000000e00800000000000a";
const SESSION: &str = "ses_01jv000000e00800000000000b";

/// Bytes in the text form of the database.
fn hex(bytes: [u8; 16]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    for _ in 0..300 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("never: {what}");
}

// Verifies: TRS-010, TRS-011, ARC-107.
#[tokio::test(flavor = "multi_thread")]
async fn the_steps_of_a_stop_reach_risk_and_sign_in_also_after_a_restart() {
    let kit = [
        kit_request::PASS_MIGRATION,
        kit_record::RECORD_MIGRATION,
        kit_request::COPIES_MIGRATION,
        kit_program::applied::APPLIED_MIGRATION,
    ];
    let all: Vec<_> = kit.iter().chain(trust::MIGRATIONS).copied().collect();
    let db = TestDb::new(&all).await;
    let limit = "SELECT kit.set_record_limit('trust', 1000, 2000)";
    db.psql("postgres", &["BEGIN", CAUSE, limit, "COMMIT"])
        .unwrap();
    let binary = env!("CARGO_BIN_EXE_service");
    let installation = Installation::new(&db, Module::Trust, binary, HOUSE).await;
    let at = (&*installation.folder, &installation.authority);
    // The first answer of `risk` does not say that it has stopped anything.
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    let risk = (Module::Risk, "wallet.v1.RiskService", risk::OPERATIONS);
    let risk = Neighbour::new(at, risk, move |_, _| {
        if count.fetch_add(1, Ordering::SeqCst) == 0 {
            return json!({});
        }
        json!({"effectiveFrom": "2026-12-01T10:00:00.000Z"})
    })
    .await;
    let sign_in = (
        Module::Identity,
        "wallet.v1.IdentityService",
        identity::OPERATIONS,
    );
    let sign_in = Neighbour::new(at, sign_in, |_, _| json!({"ended": 2})).await;
    let folder = installation.folder.join("watch");
    let (_watch, orders, key) = watch::serve(&db, &folder, &installation.authority);
    std::fs::write(installation.folder.join("keys/watch"), key).unwrap();
    let conf = installation.folder.join("service.conf");
    let before = std::fs::read_to_string(&conf).unwrap();
    let addresses = format!(
        "watch.address = {orders}\nrisk.address = {}\nidentity.address = {}\n",
        risk.address, sign_in.address
    );
    std::fs::write(&conf, before + &addresses).unwrap();
    // The sign-in also gives the lists of ended sessions; their key is not needed here.
    let key = format!("identity 04{}\n", "0a".repeat(64));
    std::fs::write(installation.folder.join("keys/lists"), key).unwrap();

    // The program died right after it had stored the stop.
    let person = hex(PERSON.parse::<PartyId>().unwrap().to_bytes());
    let session = hex(SESSION.parse::<SessionId>().unwrap().to_bytes());
    let empty = format!("INSERT INTO trust.protection (party_id) VALUES ('{person}')");
    let stop = format!(
        "UPDATE trust.protection SET stop_state = 'active', stop_no = 1, stop_by = 'person',
         stop_channel = 'app', stop_reason = 'phone_lost', stop_session = '{session}',
         stop_at = transaction_timestamp() WHERE party_id = '{person}'"
    );
    let steps = format!(
        "INSERT INTO trust.stop_step (party_id, stop_no, step)
         SELECT '{person}', 1, unnest(ARRAY['payments', 'exits', 'sessions', 'cards', 'waiting'])"
    );
    let all = ["BEGIN", CAUSE, &*empty, &*stop, &*steps, "COMMIT"];
    db.psql("postgres", &all).unwrap();
    let state = |step: &str| {
        db.ask(&format!(
            "SELECT state FROM trust.stop_step WHERE step = '{step}'"
        ))
    };
    let child = installation.start();
    until("payments are stopped", || state("payments") == "done").await;
    until("sessions are ended", || state("sessions") == "done").await;
    assert_eq!(asked.load(Ordering::SeqCst), 2, "the empty answer was none");
    let stopped = json!({"partyId": PERSON, "stop": true});
    assert_eq!(risk.asked("SetProtection"), [stopped.clone(), stopped]);
    let others = json!({"partyId": PERSON, "keptSessionId": SESSION});
    assert_eq!(
        sign_in.asked("EndSession"),
        [json!({"choice": {"others": others}})]
    );
    // What nobody answers for is never called done.
    for step in ["exits", "cards", "waiting"] {
        assert_eq!(state(step), "repeating", "{step}");
    }

    // A stop that is kept during its lift is sent again, after a restart as well.
    drop(child);
    let again = "UPDATE trust.stop_step SET state = 'repeating', done_at = NULL, sent_at = NULL,
         count = 0, next_at = transaction_timestamp() WHERE step = 'payments'";
    db.psql("postgres", &["BEGIN", CAUSE, again, "COMMIT"])
        .unwrap();
    let _child = installation.start();
    until("payments are stopped again", || state("payments") == "done").await;
    assert_eq!(asked.load(Ordering::SeqCst), 3);
}
