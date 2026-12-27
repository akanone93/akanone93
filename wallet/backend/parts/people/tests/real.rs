// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program `people` as a real process against a real database: `parties` with its master
//! keys from the file, a purpose for every read, and the same after a hard stop.

#![allow(
    unreachable_pub,
    clippy::unwrap_used,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::disallowed_types,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::indexing_slicing,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::format_collect,
    reason = "a failed step stops the test; the test reads its surroundings and starts programs"
)]

mod harness;
#[path = "harness/watch.rs"]
mod watch;

use std::collections::BTreeMap;
use std::net::TcpStream;
use std::sync::Arc;
use std::time::{Duration, Instant};

use harness::{CAUSE, Installation};
use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Declared, Module, Reading, Value, Wire};
use kit_ids::{SystemClock, SystemRandom};
use kit_program::applied::APPLIED_MIGRATION;
use kit_record::RECORD_MIGRATION;
use kit_request::{COPIES_MIGRATION, PASS_MIGRATION, Part};
use kit_testdb::TestDb;
use parties::keys::LocalKeys;
use parties::{CreateRequest, Parties, PartyApi, op};
use zeroize::Zeroizing;

const BINARY: &str = env!("CARGO_BIN_EXE_people");

async fn database() -> TestDb {
    let kit = [
        PASS_MIGRATION,
        RECORD_MIGRATION,
        COPIES_MIGRATION,
        APPLIED_MIGRATION,
    ];
    let own = [parties::MIGRATIONS, consent::MIGRATIONS].concat();
    let all: Vec<_> = kit.into_iter().chain(own).collect();
    let db = TestDb::new(&all).await;
    for schema in ["party", "consent"] {
        let limit = format!("SELECT kit.set_record_limit('{schema}', 1000, 2000)");
        db.psql("postgres", &["BEGIN", CAUSE, &limit, "COMMIT"])
            .unwrap();
    }
    db
}

/// A person, made as the program itself would with the keys of its files.
async fn stored(db: &TestDb) -> String {
    let database = db.open("people", kit_testdb::LIMITS);
    let (clock, random) = (Arc::new(SystemClock), Arc::new(SystemRandom));
    let masters = BTreeMap::from([(1, Zeroizing::new([9; 32]))]);
    let keys = LocalKeys::new(masters, clock.clone(), random.clone(), 60, 60);
    let (keys, settings) = (Arc::new(keys), parties::Settings::default());
    let outbox = Arc::new(parties::EventOutbox);
    let parties = Parties::new(clock, random, keys, &[7; 32], settings, outbox);
    let access = op::Create::OPERATION.access.iter();
    let system = access.into_iter().find(|a| a.caller == Caller::System);
    let call = Ask::by(op::Create::OPERATION, system.unwrap())
        .from_module(Module::Onboarding)
        .call()
        .unwrap();
    let admitted = Admitted::<op::Create>::check(&call).unwrap();
    let body = Value::from_iter([
        ("kind", Value::from("PARTY_KIND_PERSON")),
        ("dateOfBirth", Value::from("1990-01-01")),
        (
            "names",
            Value::from(vec![Value::from_iter([
                ("script", "PARTY_NAME_SCRIPT_LATIN"),
                ("given", "Given"),
                ("family", "Family"),
            ])]),
        ),
    ]);
    let mut ctx = kit_testdb::context(&database, "person");
    ctx.transaction(kit_db::Cause::operation("party.Test"), async |tx| {
        let request = CreateRequest::decode(body.clone(), Reading::REQUEST).unwrap();
        let made = parties.create(tx, &admitted, request).await;

        Ok::<_, kit_db::DbError>(made.map(|made| made.party_id.to_string()).ok())
    })
    .await
    .unwrap()
    .unwrap()
}

/// Calls until the status is `wanted`, which has to happen within 5 s.
async fn within(wanted: u16, call: impl AsyncFn() -> u16) -> u16 {
    let from = Instant::now();
    loop {
        let status = call().await;
        if status == wanted || from.elapsed() > Duration::from_secs(5) {
            return status;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

// Verifies: ARC-001, ARC-004, ARC-036, ARC-041, PTY-018, SAF-030.
#[tokio::test(flavor = "multi_thread")]
async fn parties_serves_those_with_a_purpose_also_after_a_hard_stop() {
    let db = database().await;
    let installation = Installation::new(&db, Module::Parties, BINARY);
    let get = ("wallet.v1.PartyService", "Get");
    let identity = (Part::home(Module::Identity).unwrap(), Module::Identity);
    let risk = (Part::home(Module::Risk).unwrap(), Module::Risk);
    // The registered purposes: without the file every call without a person is refused.
    let rules: String = [identity.1, risk.1]
        .map(|module| {
            let (name, purpose) = (module.name(), module.purposes()[0]);
            format!("party.Get {name} {purpose} 1000 party,values,fields\n")
        })
        .concat();
    let purposes = installation.folder.join("keys/purposes");
    std::fs::write(purposes, format!("instances 1\n{rules}")).unwrap();
    let id = stored(&db).await;
    assert_ne!(db.ask("SELECT count(*) FROM party.kit_outbox"), "0");
    // The rights on the parties themselves stay taken away.
    let direct = db.psql(
        "people",
        &[
            "BEGIN",
            "SET LOCAL ROLE party_write",
            "DELETE FROM party.party",
        ],
    );
    assert!(direct.unwrap_err().contains("42501"));
    let asking = |purpose: &str| {
        format!(r#"{{"partyId":"{id}","purpose":"{purpose}","fields":["date_of_birth"]}}"#)
    };
    let (read, screened) = (asking("sign_in"), asking("screening"));
    let unnamed = format!(r#"{{"partyId":"{id}","fields":["date_of_birth"]}}"#);
    let ask = async |who: (Part, Module), body: &str| {
        let answer = installation.ask(who.0, Some(who.1), get, &[], body).await;
        let answer = answer.unwrap();
        (answer.status, String::from_utf8(answer.body).unwrap())
    };

    // While the watch has never answered, nothing is written: a stop order could be in force.
    let child = installation.start();
    assert!(TcpStream::connect(installation.consent_health).is_ok());
    let create = ("wallet.v1.PartyService", "Create");
    let key = [("wallet-key", "00000000-0000-7000-8000-000000000001")];
    let body = r#"{"kind":"PARTY_KIND_PERSON"}"#;
    let held = installation
        .ask(identity.0, Some(identity.1), create, &key, body)
        .await
        .unwrap();
    assert_eq!(held.status, 503);
    assert_eq!(db.ask("SELECT count(*) FROM party.party"), "1");
    drop(child);

    let _watch = watch::start(&db, &installation);
    let child = installation.start();
    assert_eq!(
        within(200, async || ask(identity, &read).await.0).await,
        200
    );
    assert_eq!(ask(risk, &screened).await.0, 200);
    assert_eq!(ask(identity, &unnamed).await.0, 400);
    // A part whose module the register does not name for this read.
    let other = (Part::home(Module::Reporting).unwrap(), Module::Reporting);
    assert_eq!(ask(other, &read).await.0, 403);
    drop(child);
    let _again = installation.start();
    assert_eq!(
        within(200, async || ask(identity, &read).await.0).await,
        200
    );

    watch::stop(&db, 1, "part:people", "lost");
    assert_eq!(
        within(403, async || ask(identity, &read).await.0).await,
        403
    );
    assert_eq!(ask(risk, &screened).await.0, 403);
}
