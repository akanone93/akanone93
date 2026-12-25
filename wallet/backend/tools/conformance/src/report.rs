// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A run of the suite and its report in the form `connector-report-v1`, signed by the build.

use std::panic::{AssertUnwindSafe, catch_unwind};

use connectors::ConnectorReport;
use kit_contract::{Base64, Wire};
use proofs::Hash;
use serde_json::{Map, Value, json};

use crate::cases::{Done, Run, Stopwatch};
use crate::catalogue::{Case, expected};
use crate::keys::base64;
use crate::rig::Rig;
use crate::subject::Bench;

/// The version of this suite.
const SUITE: &str = "1.0";

/// What one run is told.
pub struct Options {
    /// Chooses keys, accounts, amounts and the order of the cases.
    pub seed: u64,
    /// The time of the start.
    pub now_ms: u64,
    /// `simulator` or `test-system`.
    pub against: &'static str,
    /// Digest of the settings that change behaviour.
    pub behaviour_hash: String,
    /// The settings the program is configured with.
    pub document: Map<String, Value>,
    /// Runs only these cases; every other one has then not run and has failed.
    pub only: Option<Vec<&'static str>>,
}

fn of_case(options: &Options, code: &str) -> u64 {
    let text = format!("{}.{code}", options.seed);
    let hash = Hash::of(text.as_bytes());
    let mut bytes = [0; 8];
    for (to, from) in bytes.iter_mut().zip(hash.as_bytes()) {
        *to = *from;
    }
    u64::from_be_bytes(bytes)
}

fn one(bench: &dyn Bench, options: &Options, case: &Case) -> Run {
    let skipped = options
        .only
        .as_ref()
        .is_some_and(|o| !o.contains(&case.code));
    if skipped {
        return Err("not_run");
    }
    let run = catch_unwind(AssertUnwindSafe(|| {
        let seed = of_case(options, case.code);
        // Times differ from run to run, within an hour of the start.
        let start = options.now_ms.saturating_sub(seed % 3_600_000);
        let mut rig =
            Rig::new(bench, &options.document, seed, start).ok_or("bench_cannot_start")?;
        (case.run)(&mut rig)
    }));
    run.unwrap_or(Err("crashed"))
}

fn result(case: &Case, run: &Run, taken_ms: u128) -> Value {
    let (result, remark) = match *run {
        Ok(Done::Passed) => ("PASSED", None),
        Ok(Done::NotApplicable(field)) => ("PASSED", Some(format!("not_applicable:{field}"))),
        Err(reason) => ("FAILED", Some(reason.to_owned())),
    };
    let mut entry = json!({"code": case.code,
        "result": format!("CONNECTOR_REPORT_RESULT_{result}"),
        "duration": format!("{} ms", taken_ms.min(999_999))});
    if let (Some(fields), Some(remark)) = (entry.as_object_mut(), remark) {
        fields.insert("remark".to_owned(), remark.into());
    }
    entry
}

fn unwritten(types: &[&str]) -> impl Iterator<Item = (usize, Value, bool)> {
    let missing = types.iter().filter(|t| !connectors::provable(t));
    missing.map(|kind| {
        let entry = json!({"code": format!("TYPE:{kind}"),
            "result": "CONNECTOR_REPORT_RESULT_FAILED", "duration": "0 ms",
            "remark": "not_written"});
        (usize::MAX, entry, false)
    })
}

/// Runs every case against the bench and signs what came out. Nothing is returned where the
/// program cannot be started or described in the form of a report.
#[must_use]
pub fn run(
    bench: &dyn Bench,
    options: &Options,
    sign: &dyn Fn(&[u8]) -> Vec<u8>,
) -> Option<ConnectorReport> {
    let described = Rig::new(bench, &options.document, options.seed, options.now_ms)?;
    let manifest = described.manifest;
    let mut cases: Vec<(usize, &Case)> = expected(manifest.types).enumerate().collect();
    // Another order in each run.
    cases.sort_by_key(|(_, c)| of_case(options, c.code));
    let watch = Stopwatch::start();
    let mut results: Vec<(usize, Value, bool)> = cases
        .iter()
        .map(|&(place, case)| {
            let before = Stopwatch::start();
            let run = one(bench, options, case);
            let passed = run.is_ok();
            (place, result(case, &run, before.micros() / 1_000), passed)
        })
        .collect();
    results.sort_by_key(|r| r.0);
    // The cases of a type that nobody has written yet have not run.
    results.extend(unwritten(manifest.types));
    let passed = !results.is_empty() && results.iter().all(|r| r.2);
    let taken = u64::try_from(watch.micros() / 1_000).unwrap_or(u64::MAX);
    let finished = i64::try_from(options.now_ms.saturating_add(taken)).ok()?;
    let finished = kit_ids::Instant::from_unix_millis(finished).ok()?;
    let id = Hash::of(format!("{}.{}", options.seed, options.now_ms).as_bytes());
    let hex = kit_connector::hex(id.as_bytes());
    let id = format!(
        "{}-{}-4{}-9{}-{}",
        hex.get(..8)?,
        hex.get(8..12)?,
        hex.get(12..15)?,
        hex.get(15..18)?,
        hex.get(18..30)?
    );
    let word = if passed { "PASSED" } else { "FAILED" };
    let entries: Vec<Value> = results.into_iter().map(|r| r.1).collect();
    let mut report = ConnectorReport::accept(json!({
        "id": id, "connectorName": manifest.name, "types": manifest.types,
        "version": manifest.version, "buildId": manifest.build_id,
        "behaviourHash": options.behaviour_hash, "suiteVersion": SUITE,
        "contractVersion": manifest.contract_version, "against": options.against,
        "result": format!("CONNECTOR_REPORT_RESULT_{word}"), "cases": entries,
        "finishedAt": finished.to_string(), "signature": "c2lnbg==",
    }))
    .ok()?;
    let signature = sign(&connectors::report_content(&report));
    report.signature = Base64::parse(&base64(&signature, false)).ok()?;
    Some(report)
}
