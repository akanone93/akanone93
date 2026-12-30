// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One trace through the parts, labels that stay bounded, and no way for a person into any of it.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use std::sync::Arc;

use kit_contract::Module;
use kit_ids::{CellId, FixedClock, Instant, InstitutionId, MovementId, SeededRandom};
use kit_request::{Certificate, Home, Part, Peer, admit};
use kit_telemetry::{
    Buffer, Event, Field, Logger, Metric, Metrics, Sink as _, Step, System, Trace, Vocabulary,
};
use proofs::{Env, Word as _};

const QUALITY: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../docs/quality.md"
));

struct Cert(Vec<String>);

impl Certificate for Cert {
    fn names(&self) -> &[String] {
        &self.0
    }

    fn not_before(&self) -> Instant {
        at(0)
    }

    fn not_after(&self) -> Instant {
        at(60_000)
    }
}

fn at(millis: i64) -> Instant {
    Instant::from_unix_millis(1_800_000_000_000 + millis).unwrap()
}

fn ids() -> (CellId, InstitutionId, MovementId) {
    let (clock, random) = (FixedClock::new(at(0)), SeededRandom::new(4));
    (
        CellId::new(&clock, &random),
        InstitutionId::new(&clock, &random),
        MovementId::new(&clock, &random),
    )
}

fn peer(cell: CellId) -> Peer {
    let home = Home {
        cell,
        env: Env::read("test").unwrap(),
        part: Part::named("engine").unwrap(),
    };
    let caller = home.identity(Part::named("service/transfers").unwrap());
    admit(&Cert(vec![caller]), home, at(1)).unwrap()
}

// Verifies: QLT-040, QLT-042.
#[test]
fn one_trace_goes_through_the_parts_and_none_comes_from_outside() {
    let (cell, institution, movement) = ids();
    let sink = Arc::new(Buffer::new(16));
    let random = SeededRandom::new(9);
    let edge = Trace::at_edge(&random);
    assert_ne!(edge.id(), Trace::at_edge(&random).id());
    let number = Trace::call_number(&random);
    assert_ne!(number, Trace::call_number(&random));
    assert!(!edge.header().contains(&number));
    let request = edge
        .step(&random, Step::External(System::Keys), at(0))
        .movement(movement);
    let below = Trace::from_part(&peer(cell), &request.trace().header()).unwrap();
    assert_eq!(below.id(), edge.id());
    assert_eq!(below.id().database(), kit_db::Trace::new(edge.id().bytes()));
    for header in [
        "",
        "00000000000000000000000000000000-0000000000000001",
        "0123456789abcdef0123456789ABCDEF-0000000000000001",
        "0123456789abcdef0123456789abcdef-0000000000000001\n",
        "+123456789abcdef0123456789abcdef-0000000000000001",
    ] {
        assert!(
            Trace::from_part(&peer(cell), header).is_none(),
            "{header:?}"
        );
    }
    below
        .step(&random, Step::job("a.run"), at(1))
        .end(at(8), None, &*sink);
    request.end(at(9), None, &*sink);
    let logger = Logger::new(Module::Movement, institution, sink.clone());
    logger.log(
        at(9),
        &below,
        Event::OutcomeUnknown,
        &[Field::movement(movement)],
    );
    let (lines, dropped) = sink.drain();
    assert_eq!((lines.len(), dropped), (3, 0));
    for line in &lines {
        let line: serde_json::Value = serde_json::from_str(line).unwrap();
        assert_eq!(line["trace"], edge.id().text());
    }
    for line in &lines[1..] {
        assert!(
            line.contains(&movement.to_string()),
            "found by the movement"
        );
    }
    let entry: serde_json::Value = serde_json::from_str(&lines[2]).unwrap();
    assert_eq!(entry["institution"], institution.to_string());
    assert_eq!(entry["level"], "warning");
}

// Verifies: QLT-046.
#[test]
fn a_target_that_takes_nothing_holds_nothing_up() {
    let sink = Buffer::new(2);
    for number in 0..100_000 {
        sink.offer(number.to_string());
    }
    let (lines, dropped) = sink.drain();
    assert_eq!((lines.len(), dropped), (2, 99_998));
    let own = include_str!("../Cargo.toml");
    let records = include_str!("../../record/Cargo.toml");
    assert!(!own.contains("kit-record") && !records.contains("kit-telemetry"));
}

// Verifies: QLT-041.
#[test]
fn the_metrics_are_those_of_the_table() {
    let section = QUALITY.split("\n## 3. Metrics that matter").nth(1).unwrap();
    let rows: Vec<(String, String)> = section
        .split("\n## 4.")
        .next()
        .unwrap()
        .lines()
        .filter_map(|line| {
            let first = line.split('|').nth(1)?.trim().strip_prefix('`')?;
            let (name, rest) = first.split_once('`')?;
            let labels = rest.trim().strip_prefix("by ").unwrap_or_default();
            Some((name.to_owned(), labels.to_owned()))
        })
        .collect();
    let own: Vec<(String, String)> = Metric::ALL
        .iter()
        .map(|m| (m.name().to_owned(), m.labels().join(", ")))
        .collect();
    assert_eq!(own, rows);
}

// Verifies: QLT-041, QLT-042.
#[test]
fn a_label_has_only_the_values_that_were_named() {
    for person in [
        "+251911223344",
        "Abebe Bikila",
        "4111111111111111",
        "a\nb",
        "x\"y",
        "",
    ] {
        assert!(
            Vocabulary::default().with("route", &[person]).is_none(),
            "{person}"
        );
    }
    let vocabulary = Vocabulary::default()
        .with("method", &["pin", "key"])
        .and_then(|v| v.with("result", &["ok", "refused"]))
        .unwrap();
    let metrics = Metrics::new(ids().0, vocabulary, 3);
    metrics.add(Metric::SigninResult, &["pin", "ok"], 2);
    metrics.add(Metric::SigninResult, &["pin", "ok"], 3);
    for number in 0..1000 {
        metrics.add(Metric::SigninResult, &[&format!("09{number:08}"), "ok"], 1);
    }
    metrics.add(Metric::SigninResult, &["key", "ok"], 1);
    metrics.add(Metric::SigninResult, &["key", "refused"], 1);
    metrics.set(Metric::LedgerDifference, &[], -7);
    metrics.observe(Metric::GuardSeconds, &[], 12);
    let text = metrics.export();
    assert!(text.contains("method=\"pin\",result=\"ok\"} 5"));
    assert!(text.contains("method=\"other\",result=\"ok\"} 1000"));
    assert!(text.contains("method=\"other\",result=\"other\"}"));
    assert!(!text.contains("09000"));
    assert!(text.contains("wallet_ledger_difference{cell=\"cel_"));
    assert!(text.contains("le=\"0.010\"} 0"));
    assert!(text.contains("le=\"0.015\"} 1"));
}
