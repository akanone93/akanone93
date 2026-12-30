// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The suite against the sample connector.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test may stop at a broken answer"
)]

use conformance::sample::{Fault, SampleBench, document};
use conformance::{
    Bench, CASES, Deployment, GateSetup, GateUnderTest, Options, Setup, Shared, Subject, run,
    sign_with,
};
use connectors::{ConnectorReport, ConnectorReportResult};

const NOW: u64 = 1_796_000_000_000;

fn options(seed: u64) -> Options {
    Options {
        seed,
        now_ms: NOW,
        against: "simulator",
        behaviour_hash: "bb".repeat(32),
        document: document(),
        only: None,
    }
}

fn signed(fault: Option<Fault>, options: &Options) -> ConnectorReport {
    let sign = |bytes: &[u8]| sign_with([6; 32], bytes);
    run(&SampleBench::new(fault), options, &sign).unwrap()
}

fn report(fault: Option<Fault>, seed: u64) -> ConnectorReport {
    signed(fault, &options(seed))
}

fn failed(report: &ConnectorReport) -> Vec<String> {
    let cases = report.cases.iter();
    cases
        .filter(|c| c.result == ConnectorReportResult::Failed)
        .map(|c| {
            let remark = c.remark.as_ref().map_or("", kit_contract::Code::as_str);
            format!("{} {remark}", c.code.as_str())
        })
        .collect()
}

// Verifies: CNX-100.
#[test]
fn a_good_connector_passes_every_case_and_each_that_does_not_apply_is_named() {
    let report = report(None, 2);
    assert_eq!(report.result, ConnectorReportResult::Passed);
    let codes: Vec<&str> = report.cases.iter().map(|c| c.code.as_str()).collect();
    let wanted: Vec<&str> = CASES.iter().map(|c| c.code).collect();
    assert_eq!(codes, wanted);
    assert_eq!(
        codes,
        connectors::REQUIRED_CASES
            .iter()
            .copied()
            .chain(connectors::type_cases(&[
                "payment_network",
                "core_banking",
                "message_delivery"
            ]))
            .collect::<Vec<_>>()
    );
    let remarks = report.cases.iter().filter(|c| c.remark.is_some()).count();
    assert_eq!(
        remarks, 0,
        "the sample offers every feature that a case needs"
    );
}

// Verifies: CNX-100.
// Example: CNX-103/a.
#[test]
fn each_planted_fault_fails_at_the_case_that_names_it() {
    let planted = [
        (Fault::EchoesRequest, "E2"),
        (Fault::FreshReference, "D1"),
        (Fault::UnknownIsRefused, "C7"),
        (Fault::ReadingTakesMoney, "B4"),
        (Fault::NameInRecord, "C6"),
        (Fault::TrustsSender, "F2"),
        (Fault::SumsUnchecked, "G2"),
        (Fault::AcceptedIsDone, "D6"),
        (Fault::HealthAlwaysOk, "I1"),
        (Fault::EarlyNotFound, "D3"),
        (Fault::OneUnitMore, "B1"),
        (Fault::KnowsTheTest, "E2"),
        (Fault::ReachesOutside, "A5"),
    ];
    for (fault, case) in planted {
        let report = report(Some(fault), 3);
        assert_eq!(report.result, ConnectorReportResult::Failed, "{fault:?}");
        let failed = failed(&report);
        let named = failed.iter().any(|f| f.split(' ').next() == Some(case));
        assert!(named, "{fault:?} must fail at {case}: {failed:?}");
    }
}

// Verifies: CNX-100.
#[test]
fn a_case_that_did_not_run_has_failed() {
    let mut options = options(4);
    options.only = Some(vec!["A1"]);
    let report = signed(None, &options);
    assert_eq!(report.result, ConnectorReportResult::Failed);
    assert_eq!(report.cases.len(), CASES.len());
    assert_eq!(failed(&report).len(), CASES.len() - 1);
    assert!(failed(&report).iter().all(|f| f.ends_with(" not_run")));
}

/// The good sample that also offers a type whose cases are not written.
struct Wider(SampleBench);

impl Bench for Wider {
    fn program(&self, setup: Setup) -> Box<dyn Subject> {
        self.0.program(setup)
    }
    fn system(&self, seed: u64, start_ms: u64) -> Shared {
        self.0.system(seed, start_ms)
    }
    fn gate(&self, setup: GateSetup) -> Box<dyn GateUnderTest> {
        self.0.gate(setup)
    }
    fn deployment(&self) -> &dyn Deployment {
        self
    }
}

impl Deployment for Wider {
    fn connects(&self, _: &str) -> Option<bool> {
        None
    }
    fn program_dumps(&self) -> Option<Vec<Vec<u8>>> {
        None
    }
}

// Verifies: CNX-100.
#[test]
fn what_cannot_be_tried_or_read_has_failed() {
    let sign = |bytes: &[u8]| sign_with([6; 32], bytes);
    let report = run(&Wider(SampleBench::new(None)), &options(5), &sign).unwrap();
    assert_eq!(report.result, ConnectorReportResult::Failed);
    assert_eq!(failed(&report), ["A5 cannot_be_tried", "A6 cannot_be_read"]);
    assert!(!connectors::provable("card_processor"));
}
