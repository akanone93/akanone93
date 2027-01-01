// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `people` with a release: what it says about terms is what customers have to accept.

#![allow(
    dead_code,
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

#[path = "../../service/tests/harness/configured.rs"]
mod configured;
mod harness;
#[path = "harness/persons.rs"]
mod persons;
#[path = "harness/watch.rs"]
mod watch;

use std::time::Duration;

use configured::Configured;
use harness::{CAUSE, Installation, authority};
use kit_contract::Module;
use kit_program::applied::APPLIED_MIGRATION;
use kit_record::RECORD_MIGRATION;
use kit_request::Part;
use kit_request::{COPIES_MIGRATION, PASS_MIGRATION};
use kit_testdb::TestDb;
use persons::stored;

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

const RETENTION: &str = r#"{"rules":[{"category":"marketing","periodDays":30,
    "startEvent":"consent_withdrawn","action":"delete"}]}"#;

/// The document of one text of terms, with a version for each day.
fn terms(versions: &[(&str, &str, &str)]) -> String {
    let texts = format!(
        r#""texts":[{{"language":"en","sha256":"{}"}}]"#,
        "ab".repeat(32)
    );
    let one = |(version, from, mode): &(&str, &str, &str)| {
        format!(r#"{{"version":"{version}","from":"{from}",{mode},{texts}}}"#)
    };
    let all: Vec<String> = versions.iter().map(one).collect();
    format!(r#"{{"purpose":"terms","versions":[{}]}}"#, all.join(","))
}

// Verifies: CNS-030, CNS-031, CFG-001.
#[tokio::test(flavor = "multi_thread")]
async fn the_release_and_the_age_of_a_person_decide_about_a_consent() {
    let db = database().await;
    let installation = Installation::new(&db, Module::Parties, BINARY);
    let at = (&*installation.folder, &installation.authority);
    let (configured, followed) = Configured::new(at.0, at.1, "").await;
    let (_watch, orders, key) = watch::serve(&db, &at.0.join("watch"), at.1);
    std::fs::write(at.0.join("keys/watch"), key).unwrap();
    let conf = at.0.join("people.conf");
    let file = std::fs::read_to_string(&conf).unwrap();
    std::fs::write(&conf, format!("{file}{followed}watch.address = {orders}\n")).unwrap();
    // Registration may record a consent, and `consent` may look at a date of birth for it.
    let purpose = Module::Onboarding.purposes()[0];
    let rules = format!(
        "instances 1\n\
        consent.Give onboarding {purpose} 1000 record\n\
        party.Get consent consent.Give 1000 partyId,data\n\
        party.Get consent consent.StartPrivacyRequest 1000 partyId,data\n\
        party.ListRelations consent consent.Give 1000 relations,nextPageToken\n"
    );
    std::fs::write(at.0.join("keys/purposes"), rules).unwrap();
    let grown = stored(&db, "1990-01-01").await;
    let child = stored(&db, "2020-01-01").await;
    let notice = r#""mode":"notice""#;
    let must = r#""mode":"must_accept","acceptBy":"2099-01-01""#;
    let first = ("1", "2026-01-01", notice);
    let coming = ("3", "2098-01-01", notice);
    let child_process = installation.start();
    let stored = "SELECT coalesce(string_agg(text_id || ' ' || text_version || ' ' || mode, ',' \
        ORDER BY effective_from), '') FROM consent.terms";
    let until = async |wanted: &str| {
        // The configuration is asked once a minute, and beside other suites this takes longer.
        for _ in 0..1_800 {
            if db.ask(stored) == wanted {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let log = std::fs::read_to_string(at.0.join("log")).unwrap();
        panic!("never {wanted}, but {}\n{log}", db.ask(stored));
    };
    configured.release_with("", &[("terms", "general", &terms(&[first, coming]))]);
    until("general 1 notice").await;
    // Without a rule in the release nothing may ever be deleted (`CNS-061`).
    let kept = "SELECT count(*) FROM consent.retention_rule WHERE period_days IS NOT NULL";
    assert_eq!(db.ask(kept), "0");
    let second = ("2", "2026-06-01", must);
    let newer = terms(&[first, second, coming]);
    let insights = newer.replace(r#""purpose":"terms""#, r#""purpose":"insights""#);
    let insights = insights.replace(r#""mode":"notice","#, "");
    let insights = insights.replace(&format!("{must},"), "");
    let matching = insights.replace(
        r#""purpose":"insights""#,
        r#""purpose":"contacts_matching""#,
    );
    configured.release_with(
        "",
        &[
            ("terms", "general", &newer),
            ("terms", "insights", &insights),
            ("terms", "matching", &matching),
            ("retention", "main", RETENTION),
        ],
    );
    until("general 1 notice,general 2 must_accept").await;
    let marketing = "SELECT period_days || ' ' || action FROM consent.retention_rule \
        WHERE category = 'marketing'";
    assert_eq!(db.ask(marketing), "30 delete");
    assert_eq!(db.ask(kept), "1");
    // The last day counts to its end, and each version is announced once.
    let until_when = "SELECT accept_by > '2099-01-01T12:00Z' FROM consent.terms \
        WHERE text_version = '2'";
    assert_eq!(db.ask(until_when), "t");
    let told = "SELECT count(*) FROM consent.kit_outbox WHERE kind = 'consent.termsPublished.v1'";
    assert_eq!(db.ask(told), "2");

    // Who is of age consents alone; a child without a guardian and a stranger do not.
    let onboarding = Part::home(Module::Onboarding).unwrap();
    let give_to = async |key: u8, party: &str, (purpose, text): (&str, &str)| {
        let body = format!(
            r#"{{"partyId":"{party}","purpose":"CONSENT_PURPOSE_{purpose}","textId":"{text}",
            "textVersion":"2","language":"en","method":"CONSENT_METHOD_TICK","proofRef":"screen",
            "scope":[]}}"#
        );
        let key = format!("00000000-0000-7000-8000-0000000000{key:02x}");
        let operation = ("wallet.v1.ConsentService", "Give");
        let headers = [("wallet-key", &*key)];
        let from = Some(Module::Onboarding);
        let answer = installation.ask(onboarding, from, operation, &headers, &body);
        let answer = answer.await.unwrap();
        (answer.status, String::from_utf8(answer.body).unwrap())
    };
    let give = async |key, party| give_to(key, party, ("INSIGHTS", "insights")).await;
    let done = give(1, &grown).await;
    let log = || std::fs::read_to_string(at.0.join("log")).unwrap();
    assert_eq!(done.0, 200, "{done:?}\n{}", log());
    for (key, party) in [(2, &*child), (3, "pty_01jv000000e00800000000000f")] {
        let refused = give(key, party).await;
        assert!(refused.1.contains("WLT-1508"), "{refused:?}\n{}", log());
    }
    assert_eq!(db.ask("SELECT count(*) FROM consent.record"), "1");
    // `parties` has recorded each look, also those that came from inside the program.
    let looks = "SELECT count(*) >= 3 FROM party.kit_records WHERE entry LIKE '%party.Get%'";
    assert_eq!(db.ask(looks), "t");

    // Verifies: PTY-080. `parties` hears of the consent for which it compares address books.
    let compared =
        "SELECT coalesce(string_agg(in_force::text, ','), '') FROM party.matching_consent";
    assert_eq!(db.ask(compared), "", "the other consent is none for it");
    let done = give_to(4, &grown, ("CONTACTS_MATCHING", "matching")).await;
    assert_eq!(done.0, 200, "{done:?}\n{}", log());
    for _ in 0..300 {
        if db.ask(compared) == "true" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(db.ask(compared), "true", "{}", log());

    // Verifies: CNS-074. A guardian had given it for a person who is of age now: the first round
    // after a start ends it with the grace of the setting.
    drop(child_process);
    let still = "SET LOCAL session_replication_role = replica";
    let by_guardian = format!(
        "UPDATE consent.record SET given_by = 'pty_01jv000000e00800000000000f' \
         WHERE party_id = '{grown}'"
    );
    db.psql("postgres", &["BEGIN", CAUSE, still, &by_guardian, "COMMIT"])
        .unwrap();
    let ending = "SELECT expires_at < clock_timestamp() + interval '100 days' FROM consent.record \
        WHERE purpose = 'insights'";
    assert_eq!(db.ask(ending), "f");
    let _again = installation.start();
    for _ in 0..900 {
        if db.ask(ending) == "t" {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the consent of the guardian stays\n{}", log());
}
