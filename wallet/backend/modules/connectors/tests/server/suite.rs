// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module and the reports of the real conformance suite.

use conformance::sample::{Fault, SampleBench, document};
use conformance::{Options, run, sign_with};
use connectors::{ConnectorReport, ConnectorReportResult};

use crate::reports::import;
use crate::signer::sign_report;
use crate::world::{START, World};

fn suite(fault: Option<Fault>, seed: u64) -> ConnectorReport {
    let options = Options {
        seed,
        now_ms: u64::try_from(START).unwrap() - 1_000,
        against: "simulator",
        behaviour_hash: "bb".repeat(32),
        document: document(),
        only: None,
    };
    // The key of the build, whose public half the cell holds.
    let sign = |bytes: &[u8]| sign_with([6; 32], bytes);
    run(&SampleBench::new(fault), &options, &sign).unwrap()
}

// Verifies: CNX-100, CNX-103.
// Example: CNX-103/a.
#[tokio::test]
async fn the_module_takes_the_report_of_a_good_connector_and_of_no_faulty_one() {
    let world = World::new().await;
    let good = suite(None, 11);
    assert_eq!(good.result, ConnectorReportResult::Passed);
    assert!(import(&world, good).await);
    let faults = [
        Fault::EchoesRequest,
        Fault::FreshReference,
        Fault::UnknownIsRefused,
        Fault::ReadingTakesMoney,
        Fault::NameInRecord,
        Fault::TrustsSender,
        Fault::SumsUnchecked,
        Fault::AcceptedIsDone,
    ];
    for (seed, fault) in (12..).zip(faults) {
        let mut report = suite(Some(fault), seed);
        assert_eq!(report.result, ConnectorReportResult::Failed, "{fault:?}");
        // Signed by the build and called passed, its failed case still refuses it.
        report.result = ConnectorReportResult::Passed;
        sign_report(&mut report, 6);
        assert!(!import(&world, report).await, "{fault:?}");
    }
}
