// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The search for marker values (testing §4.3): every operation of every module of this program
//! gets requests full of them, over TLS, and afterwards no marker stands in an error, in what
//! the program wrote, in its files or in its tables. This is the part of `VER-023` that one
//! program can show; metrics, events in flight, the watch and the platform have no run yet.

use std::fmt::Write as _;
use std::path::Path;

use kit_contract::{Module, Operation};
use kit_request::{EdgePart, Part, permits};
use kit_testdb::TestDb;
use serde_json::Value;
use testdata::{Rng, person_name};

use crate::harness::{HOUSE, Installation};
use crate::{BINARY, database};

/// Values that no code and no document of the system contains: the personal ones, the secret
/// ones, and one name in each script of the generator.
fn markers() -> Vec<String> {
    let fixed = [
        "Zz-Probe-Name",
        "Zz-Probe-Street 9",
        "1931-02-27",
        "+999504172635",
        "SIM00-90417263",
        "770041726351894",
        "zzProbeTokenQx7Lw2Vb9",
        "4111111111111111",
    ];
    let mut rng = Rng::new(23);
    let named = (0..6).map(|script| format!("Zz-{}", person_name(&mut rng, script)));
    fixed.into_iter().map(str::to_owned).chain(named).collect()
}

/// Every text of the request becomes the next marker, or only the free texts.
fn planted(value: &mut Value, every: bool, next: &mut impl Iterator<Item = String>) {
    match value {
        Value::String(text) if every || text.contains(' ') => {
            *text = next.next().unwrap();
        }
        Value::Array(list) => list.iter_mut().for_each(|v| planted(v, every, next)),
        Value::Object(map) => map.values_mut().for_each(|v| planted(v, every, next)),
        _ => {}
    }
}

/// The markers that this text holds, as text or as the hexadecimal digits of its bytes.
fn held(text: &str, markers: &[String]) -> Vec<String> {
    let text = text.to_lowercase();
    let hits = markers.iter().filter(|marker| {
        let plain = marker.to_lowercase();
        text.contains(&plain) || text.contains(&hex(marker))
    });
    hits.cloned().collect()
}

fn hex(text: &str) -> String {
    text.bytes().fold(String::new(), |mut out, byte| {
        write!(out, "{byte:02x}").unwrap();
        out
    })
}

/// The hits in the tables, each with the name of its table.
fn in_tables(db: &TestDb, markers: &[String]) -> Vec<String> {
    let list = "SELECT string_agg(format('%I.%I', schemaname, tablename), ' ') FROM pg_tables \
                WHERE schemaname NOT IN ('pg_catalog', 'information_schema')";
    let mut found = Vec::new();
    for table in db.ask(list).split_whitespace() {
        let rows = db.ask(&format!("SELECT string_agg(t::text, ' ') FROM {table} t"));
        found.extend(held(&rows, markers).iter().map(|m| format!("{table}: {m}")));
    }
    found
}

/// The hits in what the program wrote and in every file of its folder.
fn in_files(folder: &Path, markers: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(in_files(&path, markers));
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        for (number, line) in text.lines().enumerate() {
            let hits = held(line, markers);
            found.extend(
                hits.iter()
                    .map(|m| format!("{} {number}: {m}", path.display())),
            );
        }
    }
    found
}

/// Who asks: the first module that may open a connection to this one, or else a program of the
/// edge, with a pass. Nothing where only the module itself asks.
fn asks(operation: &Operation, server: Part) -> Option<(Part, Option<Module>)> {
    let modules = operation.access.iter().flat_map(|a| a.modules);
    let mut homes = modules.filter_map(|m| Some((Part::home(*m)?, Some(*m))));
    let edges = [EdgePart::Api, EdgePart::Portal, EdgePart::Business];
    homes.find(|(from, _)| permits(*from, server)).or_else(|| {
        let mut edges = edges.into_iter().map(Part::Edge);
        Some((edges.find(|from| permits(*from, server))?, None))
    })
}

struct Searched {
    module: Module,
    schema: &'static str,
    service: &'static str,
    operations: &'static [Operation],
}

impl Searched {
    fn samples(&self) -> Vec<Value> {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../modules");
        let path = format!("{folder}/{}/cases.json", self.module.name());
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    /// Asks everything, and gives the hits in the refusals with the number of calls.
    async fn ask_all(&self, at: &Installation, markers: &[String]) -> (Vec<String>, u32) {
        let mut next = markers.iter().cycle().cloned();
        let (mut found, mut calls) = (Vec::new(), 0_u32);
        for sample in self.samples() {
            let name = sample["operation"].as_str().unwrap();
            let operation = self.operations.iter().find(|o| o.name == name).unwrap();
            let server = Part::home(self.module).unwrap();
            let Some((from, by)) = asks(operation, server) else {
                continue;
            };
            for every in [true, false] {
                let mut body = sample["request"].clone();
                planted(&mut body, every, &mut next);
                calls += 1;
                let key = format!("00000000-0000-7000-8000-{calls:012}");
                let (pass, extra) = (format!("{{\"a\":\"{}\"}}", markers[0]), &*markers[6]);
                let mut headers = vec![("wallet-key", &*key), ("wallet-assertion", extra)];
                if by.is_none() {
                    headers.push(("wallet-pass", &pass));
                }
                let body = body.to_string();
                let answer = at.ask_with(from, by, (self.service, name), &headers, body.as_bytes());
                let answer = answer.await;
                let answer = answer.unwrap_or_else(|fault| panic!("{name}, call {calls}: {fault}"));
                if answer.status >= 400 {
                    let text = String::from_utf8(answer.body).unwrap();
                    let hits = held(&text, markers);
                    found.extend(hits.iter().map(|m| format!("{name} answers {m}")));
                }
            }
        }
        (found, calls)
    }

    async fn search(&self) {
        let db = database(self.module, self.schema).await;
        let at = Installation::new(&db, self.module, BINARY, HOUSE).await;
        let running = at.start();
        let markers = markers();
        let (mut found, calls) = self.ask_all(&at, &markers).await;
        assert!(calls > 0 && at.ready(), "{}", self.module.name());
        drop(running);
        found.extend(in_files(&at.folder, &markers));
        found.extend(in_tables(&db, &markers));
        assert!(found.is_empty(), "{}: {found:#?}", self.module.name());
    }
}

macro_rules! searched {
    ($($test:ident: $(($module:ident, $crate_:ident, $schema:literal, $service:literal))*;)*) => {$(
        #[tokio::test(flavor = "multi_thread")]
        async fn $test() {
            $(
                let one = Searched {
                    module: Module::$module,
                    schema: $schema,
                    service: concat!("wallet.v1.", $service),
                    operations: $crate_::OPERATIONS,
                };
                one.search().await;
            )*
        }
    )*};
}

searched! {
    no_marker_stays_behind_in_messages_support_and_trust:
        (Messages, messages, "message", "MessageService")
        (Support, support, "support", "SupportService")
        (Trust, trust, "trust", "TrustService")
        (Reach, reach, "reach", "ReachService");
    no_marker_stays_behind_in_operations_reporting_and_insights:
        (Operations, operations, "operations", "OpsService")
        (Reporting, reporting, "report", "ReportService")
        (Insights, insights, "insight", "InsightService")
        (Migration, migration, "migration", "MigrationService")
        (Accounts, accounts, "accounts", "AccountService");
    no_marker_stays_behind_in_transfers_payments_and_cards:
        (Transfers, transfers, "transfer", "TransferService")
        (Payments, payments, "payment", "PaymentService")
        (Cards, cards, "cards", "CardService");
    no_marker_stays_behind_in_lending_savings_and_agents:
        (Lending, lending, "lending", "LendingService")
        (Savings, savings, "savings", "SavingsService")
        (Agents, agents, "agents", "AgentService");
    no_marker_stays_behind_in_merchants_business_and_marketplace:
        (Merchants, merchants, "merchants", "MerchantService")
        (Business, business, "business", "BusinessService")
        (Marketplace, marketplace, "market", "MarketService");
}

/// The search itself finds a value that was planted on trial, in each place.
#[tokio::test(flavor = "multi_thread")]
async fn a_marker_written_on_trial_is_found_with_its_place() {
    let markers = markers();
    let db = database(Module::Trust, "trust").await;
    for (table, value) in [
        ("plain", "'a Zz-PROBE-Name b'::text"),
        ("bytes", "convert_to('+999504172635', 'UTF8')"),
        ("texts", "jsonb_build_object('a', '4111111111111111')"),
    ] {
        let make = format!("CREATE TABLE trust.{table} AS SELECT {value} AS v");
        db.psql("postgres", &[&make]).unwrap();
    }
    let mut hits = in_tables(&db, &markers);
    hits.sort();
    assert_eq!(
        hits,
        [
            "trust.bytes: +999504172635",
            "trust.plain: Zz-Probe-Name",
            "trust.texts: 4111111111111111",
        ]
    );
    let folder =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("trial-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("in")).unwrap();
    std::fs::write(folder.join("in/log"), "one\nto zzProbeTokenQx7Lw2Vb9\n").unwrap();
    let hits = in_files(&folder, &markers);
    assert!(
        hits.len() == 1 && hits[0].contains("log 1: zzProbe"),
        "{hits:?}"
    );
    std::fs::remove_dir_all(&folder).unwrap();
}
