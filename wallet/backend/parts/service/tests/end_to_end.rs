// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Each module of the program as a real process against a real database: start, one call over
//! TLS, what is refused without the other side, and its record.

#![allow(
    unreachable_pub,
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
    reason = "helpers shared between test files; a failed step stops the test; small fixed numbers, and an overflow stops the test; the test reads its surroundings and starts programs; the test starts programs and keeps its own state; short test texts are built; the values are small and fixed; the test knows the shape of its data; the names follow the terms of the documents"
)]

mod harness;
mod leaks;

use std::process::{Command, Stdio};
use std::time::Duration;

use harness::{CAUSE, HOUSE, Installation, Running};
use kit_contract::Module;
use kit_ids::PartyId;
use kit_program::applied::APPLIED_MIGRATION;
use kit_record::RECORD_MIGRATION;
use kit_request::{COPIES_MIGRATION, EdgePart, PASS_MIGRATION, Part};
use kit_testdb::TestDb;

const BINARY: &str = env!("CARGO_BIN_EXE_service");

async fn database(module: Module, schema: &str) -> TestDb {
    let own: &[_] = match module {
        Module::Messages => messages::MIGRATIONS,
        Module::Operations => operations::MIGRATIONS,
        Module::Trust => trust::MIGRATIONS,
        Module::Support => support::MIGRATIONS,
        Module::Reach => reach::MIGRATIONS,
        Module::Insights => insights::MIGRATIONS,
        Module::Accounts => accounts::MIGRATIONS,
        Module::Transfers => transfers::MIGRATIONS,
        Module::Onboarding => onboarding::MIGRATIONS,
        Module::Payments => payments::MIGRATIONS,
        Module::Cards => cards::MIGRATIONS,
        Module::Lending => lending::MIGRATIONS,
        Module::Savings => savings::MIGRATIONS,
        Module::Agents => agents::MIGRATIONS,
        Module::Merchants => merchants::MIGRATIONS,
        Module::Business => business::MIGRATIONS,
        Module::Marketplace => marketplace::MIGRATIONS,
        Module::Migration => migration::MIGRATIONS,
        _ => reporting::MIGRATIONS,
    };
    let kit = [
        PASS_MIGRATION,
        RECORD_MIGRATION,
        COPIES_MIGRATION,
        APPLIED_MIGRATION,
    ];
    let all: Vec<_> = kit.into_iter().chain(own.iter().copied()).collect();
    let db = TestDb::new(&all).await;
    let limit = format!("SELECT kit.set_record_limit('{schema}', 1000, 2000)");
    db.psql("postgres", &["BEGIN", CAUSE, &limit, "COMMIT"])
        .unwrap();
    db
}

fn denied(db: &TestDb, schema: &str) -> String {
    db.ask(&format!(
        "SELECT count(*) FROM {schema}.kit_records WHERE kind = 'denied'"
    ))
}

// Verifies: ARC-004, ARC-005, ARC-036, ARC-087, ARC-042.
#[tokio::test(flavor = "multi_thread")]
async fn messages_runs_and_refuses_what_nobody_there_can_answer() {
    let db = database(Module::Messages, "message").await;
    let installation = Installation::new(&db, Module::Messages, BINARY, HOUSE).await;
    let _child = installation.start();
    let cards = Part::home(Module::Cards).unwrap();
    let send = ("wallet.v1.MessageService", "Send");
    let key = [("wallet-key", "00000000-0000-7000-8000-000000000001")];
    let answer = installation
        .ask(cards, Some(Module::Cards), send, &key)
        .await
        .unwrap();
    let body = String::from_utf8(answer.body).unwrap();
    assert_eq!(answer.status, 400, "{body}");
    assert!(body.contains("WLT-"), "{body}");
    // A module that the certificate does not bear.
    let claim = installation
        .ask(cards, Some(Module::Lending), send, &key)
        .await
        .unwrap();
    assert_eq!(claim.status, 403);
    assert_ne!(denied(&db, "message"), "0");
}

// Verifies: ARC-004, ARC-036, ARC-087.
#[tokio::test(flavor = "multi_thread")]
async fn operations_reporting_and_migration_run_and_refuse_persons_without_keys() {
    let cases = [
        (
            Module::Operations,
            "operations",
            "wallet.v1.OpsService",
            "ListViews",
        ),
        (
            Module::Reporting,
            "report",
            "wallet.v1.ReportService",
            "ListReports",
        ),
        (
            Module::Migration,
            "migration",
            "wallet.v1.MigrationService",
            "ListRuns",
        ),
    ];
    for (module, schema, service, operation) in cases {
        let db = database(module, schema).await;
        let installation = Installation::new(&db, module, BINARY, HOUSE).await;
        let _child = installation.start();
        let portal = Part::Edge(EdgePart::Portal);
        let at = (service, operation);
        // No module and no pass: nobody.
        let nobody = installation.ask(portal, None, at, &[]).await.unwrap();
        assert_eq!(nobody.status, 403, "{operation}");
        let pass = [("wallet-pass", "{}")];
        let person = installation.ask(portal, None, at, &pass).await.unwrap();
        assert_eq!(person.status, 401, "{operation}");
        assert_eq!(denied(&db, schema), "2", "{operation}");
    }
}

// Verifies: ARC-004, ARC-036, ARC-087.
#[tokio::test(flavor = "multi_thread")]
async fn trust_support_and_reach_run_and_refuse_who_is_not_allowed() {
    let cases = [
        (
            Module::Trust,
            "trust",
            "wallet.v1.TrustService",
            "GetSecurityOverview",
        ),
        (
            Module::Support,
            "support",
            "wallet.v1.SupportService",
            "SearchHelp",
        ),
        (
            Module::Reach,
            "reach",
            "wallet.v1.ReachService",
            "GetPreferences",
        ),
    ];
    for (module, schema, service, operation) in cases {
        let db = database(module, schema).await;
        let installation = Installation::new(&db, module, BINARY, HOUSE).await;
        let child = installation.start();
        let app = Part::Edge(EdgePart::Api);
        let at = (service, operation);
        let nobody = installation.ask(app, None, at, &[]).await.unwrap();
        assert_eq!(nobody.status, 403, "{operation}");
        let pass = [("wallet-pass", "{}")];
        let person = installation.ask(app, None, at, &pass).await.unwrap();
        assert_eq!(person.status, 401, "{operation}");
        // Stopped hard and started again: it serves and refuses as before.
        drop(child);
        let _again = installation.start();
        let still = installation.ask(app, None, at, &pass).await.unwrap();
        assert_eq!(still.status, 401, "{operation}");
        assert_eq!(denied(&db, schema), "3", "{operation}");
    }
}

// Verifies: ARC-004, ARC-036.
#[tokio::test(flavor = "multi_thread")]
async fn insights_needs_its_currency_and_refuses_who_is_not_allowed() {
    let db = database(Module::Insights, "insight").await;
    let installation = Installation::new(&db, Module::Insights, BINARY, HOUSE).await;
    let _child = installation.start();
    let at = ("wallet.v1.InsightService", "GetOverview");
    let app = Part::Edge(EdgePart::Api);
    let nobody = installation.ask(app, None, at, &[]).await.unwrap();
    assert_eq!(nobody.status, 403);
    assert_eq!(denied(&db, "insight"), "1");
}

const PERSON: &str = "pty_01jv000000e00800000000000a";

/// Waits until the program has told its staff about this.
async fn told(installation: &Installation, about: &str) -> bool {
    let log = installation.folder.join("log");
    for _ in 0..600 {
        if std::fs::read_to_string(&log).unwrap().contains(about) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

/// The code with which `reach` refuses the channel for a person, asked by the sign-in.
async fn ussd(installation: &Installation) -> (u16, String) {
    let at = ("wallet.v1.ReachService", "CheckUssdAccess");
    let from = Part::home(Module::Identity).unwrap();
    let body = format!(r#"{{"partyId":"{PERSON}"}}"#);
    let body = body.as_bytes();
    let answer = installation.ask_with(from, Some(Module::Identity), at, &[], body);
    let answer = answer.await.unwrap();
    (answer.status, String::from_utf8(answer.body).unwrap())
}

// Verifies: CFG-111, CFG-112.
#[tokio::test(flavor = "multi_thread")]
async fn a_released_value_acts_without_a_restart_and_a_useless_one_never_does() {
    let db = database(Module::Reach, "reach").await;
    // The country wants the choice of the person; this one has chosen the channel.
    let person = PERSON.parse::<PartyId>().unwrap().to_bytes();
    let person: String = person.iter().map(|byte| format!("{byte:02x}")).collect();
    let choice = format!(
        "INSERT INTO reach.preference (party_id, ussd, cause_id) \
         VALUES ('{person}', 'on', kit.current_cause())"
    );
    db.psql("postgres", &["BEGIN", CAUSE, &choice, "COMMIT"])
        .unwrap();
    let off = r#""reach.ussdEnabled":"off""#;
    let installation = Installation::chosen(&db, Module::Reach, BINARY, HOUSE, off).await;
    let _child = installation.start();
    assert!(ussd(&installation).await.1.contains("WLT-2473"));
    installation
        .configured
        .release(r#""reach.ussdEnabled":"on""#);
    let mut on = String::new();
    for _ in 0..200 {
        on = ussd(&installation).await.1;
        if !on.contains("WLT-2473") {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!on.contains("WLT-2473"), "{on}");
    // A threshold that the module cannot hold leaves the whole earlier release in force.
    let useless = r#""reach.gapThreshold":"4000","reach.ussdEnabled":"off""#;
    installation.configured.release(useless);
    let mut same = true;
    for _ in 0..200 {
        same = same && ussd(&installation).await.1 == on;
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(same && told(&installation, "config.unusable").await);
}

// Verifies: CFG-012 (E).
#[tokio::test(flavor = "multi_thread")]
async fn a_program_whose_configuration_is_silent_is_no_longer_ready_and_changes_nothing() {
    silent(Module::Trust, "trust").await;
}

// Verifies: CFG-011, CFG-012 (E).
#[tokio::test(flavor = "multi_thread")]
async fn operations_follows_the_releases_as_every_other_program() {
    silent(Module::Operations, "operations").await;
}

/// Starts with a release, and is no longer ready once the server of releases is silent.
async fn silent(module: Module, schema: &str) {
    let db = database(module, schema).await;
    let installation = Installation::new(&db, module, BINARY, HOUSE).await;
    let _child = installation.start();
    installation.configured.stop();
    let mut ready = true;
    for _ in 0..600 {
        ready = installation.ready();
        if !ready {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(!ready);
    assert!(told(&installation, "config.stale").await);
}

/// A module that asks others: its scheme, its service, and one operation with the module that
/// asks it, its content and the status and code of the answer.
struct Asked {
    module: Module,
    schema: &'static str,
    service: &'static str,
    operation: &'static str,
    by: Option<Module>,
    body: &'static str,
    status: u16,
}

const fn asked(
    (module, schema): (Module, &'static str),
    (service, operation): (&'static str, &'static str),
    (by, body, status): (Option<Module>, &'static str, u16),
) -> Asked {
    Asked {
        module,
        schema,
        service,
        operation,
        by,
        body,
        status,
    }
}

const ASKED: &[Asked] = &[
    asked(
        (Module::Onboarding, "onboarding"),
        ("wallet.v1.OnboardingService", "Start"),
        (None, "{}", 401),
    ),
    asked(
        (Module::Accounts, "accounts"),
        ("wallet.v1.AccountService", "RebuildIndex"),
        (Some(Module::Support), "{}", 503),
    ),
    asked(
        (Module::Transfers, "transfer"),
        ("wallet.v1.TransferService", "ResolveReceiver"),
        (Some(Module::Trust), "{}", 503),
    ),
    asked(
        (Module::Payments, "payment"),
        ("wallet.v1.PaymentService", "ListBillers"),
        (Some(Module::Reporting), "{}", 200),
    ),
    asked(
        (Module::Cards, "cards"),
        ("wallet.v1.CardService", "Freeze"),
        (Some(Module::Trust), "{}", 503),
    ),
    asked(
        (Module::Lending, "lending"),
        ("wallet.v1.LendingService", "RunDayEnd"),
        (
            Some(Module::Insights),
            r#"{"businessDate":"2020-01-01"}"#,
            503,
        ),
    ),
    asked(
        (Module::Savings, "savings"),
        ("wallet.v1.SavingsService", "CreateGoal"),
        (None, "{}", 401),
    ),
    asked(
        (Module::Agents, "agents"),
        ("wallet.v1.AgentService", "FindOutlets"),
        (None, "{}", 401),
    ),
    asked(
        (Module::Merchants, "merchants"),
        ("wallet.v1.MerchantService", "ResolveCode"),
        (Some(Module::Payments), r#"{"code":"123456"}"#, 400),
    ),
    asked(
        (Module::Business, "business"),
        ("wallet.v1.BusinessService", "ListInvoices"),
        (None, "{}", 401),
    ),
    asked(
        (Module::Marketplace, "market"),
        ("wallet.v1.MarketService", "ListMiniApps"),
        (None, "{}", 401),
    ),
];

// Verifies: ARC-004, ARC-036, ARC-087, IDN-124.
#[tokio::test(flavor = "multi_thread")]
async fn every_module_that_asks_others_runs_answers_and_refuses_nobody() {
    for case in ASKED {
        let db = database(case.module, case.schema).await;
        let installation = Installation::new(&db, case.module, BINARY, HOUSE).await;
        let _child = installation.start();
        let at = (case.service, case.operation);
        if let Some(by) = case.by {
            let key = [("wallet-key", "00000000-0000-7000-8000-000000000001")];
            let from = Part::home(by).unwrap();
            let body = case.body.as_bytes();
            let answer = installation.ask_with(from, Some(by), at, &key, body);
            let answer = answer.await.unwrap();
            let text = String::from_utf8(answer.body).unwrap();
            assert_eq!(answer.status, case.status, "{} {text}", case.operation);
        }
        let app = Part::Edge(match case.module {
            Module::Business => EdgePart::Business,
            _ => EdgePart::Api,
        });
        let nobody = installation.ask(app, None, at, &[]).await.unwrap();
        assert_eq!(nobody.status, 403, "{}", case.operation);
        let pass = [("wallet-pass", "{}")];
        let person = installation.ask(app, None, at, &pass).await.unwrap();
        assert_eq!(person.status, 401, "{}", case.operation);
        assert_ne!(denied(&db, case.schema), "0", "{}", case.operation);
        shares(&installation, case.module, case.service).await;
    }
}

/// A module answers the interfaces that it shares with others under their full names, to their
/// callers alone.
async fn shares(installation: &Installation, module: Module, service: &'static str) {
    let party = format!(r#"{{"partyId":"{PERSON}"}}"#);
    let wallet = r#"{"walletId":"wal_01jv000000e00800000000000a"}"#;
    for (name, by, body, field) in [
        (
            "ClosureParticipant.ListObligations",
            Module::Onboarding,
            party.as_str(),
            "obligations",
        ),
        ("WalletUse.ListUses", Module::Wallets, wallet, "uses"),
    ] {
        let has = kit_request::shares(by, module, name);
        let (from, other) = (
            Part::home(by).unwrap(),
            Part::home(Module::Reporting).unwrap(),
        );
        let at = (service, name);
        let answer = installation.ask_with(from, Some(by), at, &[], body.as_bytes());
        let answer = answer.await;
        let asked = installation.ask_with(other, Some(Module::Reporting), at, &[], body.as_bytes());
        let refused = asked.await;
        if !has {
            // Nothing is there: the program answers no form that a module would give.
            let mut given = [answer, refused].into_iter().flatten();
            assert!(given.all(|one| one.status >= 400), "{module:?} {name}");
            continue;
        }
        let answer = answer.unwrap();
        let text = String::from_utf8(answer.body).unwrap();
        assert_eq!(answer.status, 200, "{module:?} {name} {text}");
        let found: serde_json::Value = serde_json::from_str(&text).unwrap();
        // An empty list is left out of an answer. The cards cannot ask for the credit of a card
        // here, and what is not known holds the closing.
        let held = if (module, field) == (Module::Cards, "obligations") {
            serde_json::json!([{ "action": "check_credit", "kind": "OBLIGATION_KIND_LOAN" }])
        } else {
            serde_json::Value::Null
        };
        assert!(
            found.is_object() && found[field] == held,
            "{module:?} {name} {text}"
        );
        assert_eq!(refused.unwrap().status, 403, "{module:?} {name}");
    }
}

// Verifies: ARC-004.
#[tokio::test(flavor = "multi_thread")]
async fn a_program_with_the_user_of_another_module_or_an_unknown_module_does_not_start() {
    let db = database(Module::Trust, "trust").await;
    let installation = Installation::new(&db, Module::Trust, BINARY, HOUSE).await;
    let file = installation.folder.join("service.conf");
    let good = std::fs::read_to_string(&file).unwrap();
    for wrong in [
        format!("{good}database.user = message\n"),
        good.replace("module = trust", "module = nothing"),
    ] {
        std::fs::write(&file, wrong).unwrap();
        let log = installation.folder.join("log");
        let out = std::fs::File::create(&log).unwrap();
        let mut child = installation.command();
        child.stdout(Stdio::null()).stderr(Stdio::from(out));
        let mut child = child.spawn().map(Running).unwrap();
        let mut ended = None;
        for _ in 0..600 {
            ended = child.0.try_wait().unwrap();
            if ended.is_some() || installation.ready() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(ended.is_some_and(|status| !status.success()));
    }
}

// Verifies: ARC-001.
#[test]
fn the_program_holds_only_the_crates_of_its_list() {
    let out = Command::new(env!("CARGO"))
        .args([
            "tree",
            "-p",
            "service-part",
            "-e",
            "normal",
            "--prefix",
            "none",
        ])
        .args(["--format", "{lib}"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let mut found: Vec<&str> = text
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .collect();
    found.sort_unstable();
    found.dedup();
    let path = format!(
        "{}/../../../registers/parts/service.crates",
        env!("CARGO_MANIFEST_DIR")
    );
    let listed = std::fs::read_to_string(&path).unwrap_or_default();
    let listed: Vec<&str> = listed.lines().filter(|l| !l.starts_with('#')).collect();
    assert_eq!(
        found,
        listed,
        "the list {path} differs:\n{}",
        found.join("\n")
    );
}

/// A module with its schema, a kind of its documents, and one that it can use and one not.
type Case = (Module, &'static str, &'static str, [String; 2]);

fn cases() -> Vec<Case> {
    // Each faulty one satisfies its schema: what breaks the schema is refused before.
    let check = |checks: &str| {
        format!(
            r#"{{"contractVersion":"1","classes":[{{"code":"shop","services":["cash_in"],
            "checks":{checks},"payout":"daily","maxOutlets":1,"maxAssistants":0}}]}}"#
        )
    };
    let category = |papers: u8| {
        format!(
            r#"{{"contractVersion":"1","categories":[{{"code":"5912","class":"restricted",
            "papers":{papers}}}]}}"#
        )
    };
    let terms = |first: u8| {
        format!(
            r#"{{"versions":[{{"version":1,"from":"2026-01-01","currencyCode":"ETB",
            "dayCount":"actual_365","taxPpm":0,"islamic":false,"minimumMinor":1,"maximumMinor":9,
            "termDays":[30],"earlyRatePpm":0,"partialAllowed":false,
            "tiers":[{{"code":"a","fromMinor":{first},"ratePpm":10}}]}}]}}"#
        )
    };
    let card = |forms: &str| {
        format!(
            r#"{{"kind":"wallet","forms":{forms},"minLevel":1,"maximum":{{}},"renews":false,
            "switches":{{"online":true,"abroad":false,"contactless":true,"cashMachine":true,
            "magneticStripe":false}}}}"#
        )
    };
    let decision = r#"{"decision":{"version":1,"rules":[{"field":"age","least":18,
        "reason":"age","refuses":true}]}}"#;
    let biller = |kind: &str| {
        format!(
            r#"{{"kind":"bill","currencyCode":"ETB","category":"water","region":"north",
            "names":[{{"language":"en","text":"City water"}}],
            "amountRule":{{"kind":"range","partialAllowed":true,"overpayAllowed":false}},
            "fields":[{{"key":"meter","labels":[{{"language":"en","text":"Meter"}}],
            "type":"{kind}","minLength":8,"maxLength":8,"checkRule":"none",
            "identifies":true}}]}}"#
        )
    };
    vec![
        (
            Module::Payments,
            "payment",
            "billers",
            [biller("digits"), biller("choice")],
        ),
        (
            Module::Lending,
            "lending",
            "loan_products",
            [decision.to_owned(), r#"{"versions":[]}"#.to_owned()],
        ),
        (
            Module::Savings,
            "savings",
            "savings_products",
            [terms(0), terms(1)],
        ),
        (
            Module::Cards,
            "cards",
            "card_products",
            [card(r#"["virtual"]"#), card("[]")],
        ),
        (
            Module::Agents,
            "agents",
            "agent_classes",
            [check(r#"["licence"]"#), check("[]")],
        ),
        (
            Module::Merchants,
            "merchants",
            "merchant_categories",
            [category(1), category(0)],
        ),
    ]
}

// Verifies: CFG-001, CFG-113, AGT-003, MER-004.
#[tokio::test(flavor = "multi_thread")]
async fn a_document_of_rules_reaches_its_module_and_a_faulty_one_stops_the_start() {
    for (module, schema, kind, [good, faulty]) in cases() {
        let db = database(module, schema).await;
        let installation = Installation::new(&db, module, BINARY, HOUSE).await;
        installation
            .configured
            .release_with("", &[(kind, "default", &good)]);
        drop(installation.start());
        installation
            .configured
            .release_with("", &[(kind, "default", &faulty)]);
        let mut child = installation
            .command()
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(Running)
            .unwrap();
        let mut ended = None;
        for _ in 0..200 {
            assert!(!installation.ready(), "{kind}");
            ended = child.0.try_wait().unwrap();
            if ended.is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(ended.is_some_and(|status| !status.success()), "{kind}");
    }
}
