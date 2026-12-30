// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Conformance reports: signed by the build, checked by the module itself.

use connectors::{
    ConnectorApi, ConnectorReport, ImportReportRequest, ListCallsRequest, ListConnectorsRequest,
    ListReportsRequest, StartConformanceRequest, op,
};
use kit_contract::testing::{Ask, admitted};
use kit_contract::{Admitted, Caller, Code, Declared, Wire};
use serde_json::json;

use crate::calls::{pay, round};
use crate::signer::{STRANGER, sign_report};
use crate::world::{START, World};

pub(crate) fn staff<O: Declared>() -> Admitted<O> {
    let ask = Ask::new(O::OPERATION, Caller::Staff).unwrap();
    crate::world::fresh(&ask)
}

/// A passed report with every case about the registered build.
pub(crate) fn report(n: u8, finished: i64) -> ConnectorReport {
    let finished = kit_ids::Instant::from_unix_millis(finished).unwrap();
    let cases = connectors::REQUIRED_CASES
        .into_iter()
        .chain(connectors::type_cases(&["payment_network"]));
    let cases: Vec<_> = cases
        .map(|code| {
            json!({"code": code, "result": "CONNECTOR_REPORT_RESULT_PASSED", "duration": "40 ms"})
        })
        .collect();
    let mut report = ConnectorReport::accept(json!({
        "id": format!("00000000-0000-4000-9000-0000000000{n:02}"),
        "connectorName": "iso20022-online", "types": ["payment_network"], "version": "1.4.0",
        "buildId": "09".repeat(32), "behaviourHash": "bb".repeat(32), "suiteVersion": "1.0",
        "contractVersion": "1.0", "against": "simulator",
        "result": "CONNECTOR_REPORT_RESULT_PASSED",
        "cases": cases,
        "finishedAt": finished.to_string(), "signature": "c2lnbg==",
    }))
    .unwrap();
    sign_report(&mut report, 6);
    report
}

pub(crate) async fn import(world: &World, report: ConnectorReport) -> bool {
    let admitted = staff::<op::ImportReport>();
    let request = ImportReportRequest { report };
    let done = change!(world, op::ImportReport, import_report, admitted, request);
    done.is_ok()
}

fn stored(world: &World) -> String {
    world
        .db
        .ask("SELECT count(*) FROM connector.conformance_report")
}

// Verifies: CNX-100, CNX-101, VER-110.
#[tokio::test]
async fn a_report_is_taken_only_if_the_build_signed_it_and_it_says_what_its_cases_say() {
    let world = World::new().await;
    let day = 86_400_000;
    // Signed by an unknown key.
    let mut stranger = report(1, START);
    sign_report(&mut stranger, STRANGER);
    assert!(!import(&world, stranger).await);
    // Changed after it was signed.
    let mut altered = report(1, START);
    altered.version = Code::parse("1.4.1").unwrap();
    assert!(!import(&world, altered).await);
    // Says passed with one failed case, or with no case.
    let mut failed = report(1, START);
    failed.cases[0].result = connectors::ConnectorReportResult::Failed;
    sign_report(&mut failed, 6);
    assert!(!import(&world, failed.clone()).await);
    let mut empty = report(1, START);
    empty.cases.clear();
    sign_report(&mut empty, 6);
    assert!(!import(&world, empty).await);
    // A case left out, or given twice in the place of another.
    let mut short = report(1, START);
    short.cases.pop();
    sign_report(&mut short, 6);
    assert!(!import(&world, short).await);
    let mut doubled = report(1, START);
    doubled.cases[1] = doubled.cases[0].clone();
    sign_report(&mut doubled, 6);
    assert!(!import(&world, doubled).await);
    // Too old, or ended in the future.
    assert!(!import(&world, report(1, START - 181 * day)).await);
    assert!(!import(&world, report(1, START + day)).await);
    assert_eq!(stored(&world), "0");
    // A genuine one, again, and another under its ID.
    assert!(import(&world, report(1, START)).await);
    assert!(import(&world, report(1, START)).await);
    assert!(!import(&world, report(1, START - day)).await);
    // A failed report that says so is kept.
    failed.id = report(2, START).id;
    failed.result = connectors::ConnectorReportResult::Failed;
    sign_report(&mut failed, 6);
    assert!(import(&world, failed).await);
    assert_eq!(stored(&world), "2");
    // The database refuses a passed report with a failed case by itself.
    let forged =
        world.by_hand("UPDATE connector.conformance_report SET passed = true WHERE NOT passed");
    assert!(forged.is_err());
    let mut ctx = world.context();
    let request = ListReportsRequest {
        connector_name: None,
        page_size: Some(1),
        page_token: None,
    };
    let page = world
        .module
        .list_reports(&mut ctx, &staff::<op::ListReports>(), request)
        .await
        .unwrap();
    assert_eq!(page.reports.len(), 1);
    assert!(page.next_page_token.is_some());
}

async fn start(world: &World) -> Result<String, String> {
    let mut ctx = world.context();
    let request = StartConformanceRequest {
        connector_id: Code::parse("net-a").unwrap(),
        against: Code::parse("simulator").unwrap(),
    };
    let admitted = staff::<op::StartConformance>();
    let done = world
        .module
        .start_conformance(&mut ctx, &admitted, request)
        .await;
    done.map(|a| a.report.id.as_str().to_owned())
        .map_err(|halt| format!("{halt:?}"))
}

// Verifies: CNX-100.
#[tokio::test]
async fn a_run_stores_only_a_proven_report_about_the_registered_build() {
    let world = World::new().await;
    world.open("net-a").await;
    let other = {
        let mut other = report(1, START);
        other.build_id = kit_contract::Hash::parse(&"01".repeat(32)).unwrap();
        sign_report(&mut other, 6);
        other
    };
    *world.around.report.lock().unwrap() = Some(other);
    assert!(start(&world).await.unwrap_err().contains("WLT-1610"));
    assert_eq!(stored(&world), "0");
    *world.around.report.lock().unwrap() = Some(report(2, START));
    assert!(start(&world).await.is_ok());
    assert_eq!(stored(&world), "1");
}

// The lists of the log and of the connectors.
// Verifies: CNX-036.
#[tokio::test]
async fn a_module_lists_only_its_own_calls_and_every_connector_with_its_slots() {
    let world = World::new().await;
    world.open("net-a").await;
    pay(&world, 1).await;
    round(&world).await;
    let mut ctx = world.context();
    let filters = ListCallsRequest {
        connector_id: Some(Code::parse("net-a").unwrap()),
        state: None,
        class: None,
        movement_id: None,
        from: None,
        until: None,
        page_size: None,
        page_token: None,
    };
    for (module, count) in [
        (kit_contract::Module::Movement, 1),
        (kit_contract::Module::Transfers, 0),
    ] {
        let caller = crate::calls::admitted::<op::ListCalls>(module);
        let found = world
            .module
            .list_calls(&mut ctx, &caller, filters.clone())
            .await
            .unwrap();
        assert_eq!(found.calls.len(), count, "{module:?}");
    }
    let request = ListConnectorsRequest {
        r#type: Some(Code::parse("payment_network").unwrap()),
        page_size: None,
        page_token: None,
    };
    let caller = admitted::<op::ListConnectors>(Caller::Staff).unwrap();
    let found = world
        .module
        .list_connectors(&mut ctx, &caller, request)
        .await
        .unwrap();
    let status = &found.connectors[0];
    assert_eq!(
        (status.slots_used, status.slots_total, status.open_calls),
        (0, 20, 0)
    );
}
