// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Runs, files and rights, attacked: no source, open days, a ledger that differs, the same
//! request twice, a task that stops, a person without the right, personal data.

use kit_contract::{Code, Token};
use kit_errors::GeneralError;
use kit_ids::{BusinessDate, ReportId};
use reporting::{
    Alert, CancelReportRequest, DownloadReportRequest, GetReportRequest, ListReportsRequest,
    ReportError, ReportFormat, ReportParameter, ReportRun, ReportState, RequestReportRequest,
    Scheduled, Total, op,
};

use crate::world::{
    BASE, CHECKER, DAY_MILLIS, MAKER, NOW, Stop, World, change, general, read, refused,
    staff_with_key,
};

pub(crate) const DAY: &str = "2026-11-30";

pub(crate) fn request(code: &str, day: &str) -> RequestReportRequest {
    RequestReportRequest {
        definition_code: Code::parse(code).unwrap(),
        period_from: BusinessDate::parse(day).unwrap(),
        period_to: BusinessDate::parse(day).unwrap(),
        format: ReportFormat::Csv,
        parameters: Vec::new(),
    }
}

pub(crate) async fn balances(world: &World, rows: &[(&str, &str, i64)]) {
    world.fill("ledger_balances", DAY, rows).await;
}

pub(crate) async fn ask(
    world: &World,
    code: &str,
    permissions: &[&str],
) -> Result<ReportRun, Stop> {
    let admitted = world.staff::<op::RequestReport>(MAKER, permissions);
    change!(world, request_report, admitted, request(code, DAY)).map(|a| a.report)
}

pub(crate) async fn run_of(world: &World, id: ReportId) -> ReportRun {
    let admitted = world.staff::<op::GetReport>(MAKER, &BASE);
    let request = GetReportRequest { report_id: id };
    read!(world, get_report, admitted, request).unwrap().report
}

async fn fetch(
    world: &World,
    who: &str,
    permissions: &[&str],
    id: ReportId,
    position: u32,
) -> Result<String, Stop> {
    let admitted = world.staff::<op::DownloadReport>(who, permissions);
    let request = DownloadReportRequest {
        report_id: id,
        position,
    };
    let answer = read!(world, download_report, admitted, request)?;
    Ok(answer.part.content.as_str().to_owned())
}

// Verifies: RPT-001, RPT-004, RPT-014, RPT-025.
#[tokio::test]
async fn a_report_of_a_closed_day_is_made_encrypted_and_recorded() {
    let world = World::new().await;
    balances(
        &world,
        &[("a", "cash", 12_345), ("b", "cash", 5), ("c", "due", -7)],
    )
    .await;
    let queued = ask(&world, "trial_balance", &BASE).await.unwrap();
    assert_eq!(queued.state, ReportState::Queued);
    assert_eq!(queued.sha256, None);
    world.work().await;
    let run = run_of(&world, queued.id).await;
    assert_eq!((run.state, run.rows), (ReportState::Ready, 2));
    assert!(run.data_as_of.is_some());
    assert_eq!(run.totals.len(), 1);
    assert_eq!(run.totals[0].total.minor_units(), 12_343);
    let content = fetch(&world, MAKER, &BASE, run.id, 0).await.unwrap();
    // business_date,category,amount,currency,records / cash 123.50 / due -0.07 / total
    let file = "YnVzaW5lc3NfZGF0ZSxjYXRlZ29yeSxhbW91bnQsY3VycmVuY3kscmVjb3JkcwoyMDI2LTExLTMwLGNhc2gsMTIzLjUwLFVTRCwyCjIwMjYtMTEtMzAsZHVlLC0wLjA3LFVTRCwxCnRvdGFsLCwxMjMuNDMsVVNELAo=";
    assert_eq!(content, file);
    let stored = world.fakes.files.lock().unwrap().values().next().cloned();
    assert!(!stored.unwrap().windows(4).any(|w| w == b"cash"));
    assert_eq!(
        world.count("SELECT count(*) FROM report.download WHERE staff_id LIKE 'stf_%'"),
        1
    );
    assert_eq!(
        world.count("SELECT count(*) FROM report.kit_outbox WHERE kind = 'report.ready.v1'"),
        1
    );
}

// Verifies: RPT-005, RPT-006, RPT-010.
// Example: RPT-010/a.
#[tokio::test]
async fn nothing_is_made_from_open_or_missing_data() {
    let world = World::new().await;
    refused(
        ask(&world, "trial_balance", &BASE).await,
        ReportError::DataNotCurrent,
    );
    balances(&world, &[("a", "cash", 1)]).await;
    world.fakes.open_days.lock().unwrap().push(DAY.to_owned());
    refused(
        ask(&world, "trial_balance", &BASE).await,
        ReportError::DayNotClosed,
    );
    let mut context = world.context();
    let day = BusinessDate::parse(DAY).unwrap();
    let filled = world
        .module
        .fill(&mut context, "ledger_balances", day)
        .await;
    assert!(filled.is_err(), "an open day was filled");
    assert_eq!(world.count("SELECT count(*) FROM report.run"), 0);
}

// Verifies: RPT-011.
// Example: RPT-011/a.
#[tokio::test]
async fn a_report_that_differs_from_the_ledger_is_blocked_and_has_no_file() {
    let world = World::new().await;
    balances(&world, &[("a", "cash", 100)]).await;
    world.fakes.extra.lock().unwrap().push(Total {
        category: "due".to_owned(),
        currency: Some("USD".to_owned()),
        minor_units: Some(1),
        records: 1,
    });
    let run = ask(&world, "trial_balance", &BASE).await.unwrap();
    world.work().await;
    let run = run_of(&world, run.id).await;
    assert_eq!(run.state, ReportState::Blocked);
    assert_eq!(run.reason_code.unwrap().as_str(), "ledger_differs");
    assert_eq!(run.sha256, None);
    assert!(world.fakes.files.lock().unwrap().is_empty());
    let alerts = world.fakes.alerts.lock().unwrap().clone();
    assert_eq!(alerts, [Alert::LedgerDiffers(run.id)]);
    general(
        fetch(&world, MAKER, &BASE, run.id, 0).await,
        GeneralError::NotFound,
    );
}

// Verifies: RPT-012, RPT-013, RPT-024.
// Example: RPT-012/a.
// Example: RPT-013/a.
#[tokio::test]
async fn equal_data_gives_an_equal_file_and_a_correction_a_new_run() {
    let world = World::new().await;
    balances(&world, &[("a", "cash", 100), ("b", "due", 3)]).await;
    let first = ask(&world, "trial_balance", &BASE).await.unwrap();
    let again = ask(&world, "trial_balance", &BASE).await.unwrap();
    assert_eq!(first.id, again.id);
    world.work().await;
    let first = run_of(&world, first.id).await;
    world.set_clock(NOW + DAY_MILLIS);
    balances(&world, &[("a", "cash", 100), ("b", "due", 3)]).await;
    let second = ask(&world, "trial_balance", &BASE).await.unwrap();
    world.work().await;
    let second = run_of(&world, second.id).await;
    assert_ne!(second.id, first.id);
    assert_eq!(second.sha256, first.sha256);
    assert_eq!((second.supersedes, second.changed_lines), (None, 0));
    world.set_clock(NOW + 2 * DAY_MILLIS);
    balances(&world, &[("a", "cash", 101)]).await;
    let third = ask(&world, "trial_balance", &BASE).await.unwrap();
    world.work().await;
    let third = run_of(&world, third.id).await;
    assert_eq!(
        (third.supersedes, third.changed_lines),
        (Some(second.id), 2)
    );
    assert_eq!(run_of(&world, first.id).await.sha256, first.sha256);
    assert!(fetch(&world, MAKER, &BASE, first.id, 0).await.is_ok());
    assert_eq!(
        world.count("SELECT count(*) FROM report.run_difference WHERE change <> 'added'"),
        2
    );
}

// Verifies: RPT-024.
#[tokio::test(flavor = "multi_thread")]
async fn two_requests_at_once_and_a_key_used_twice_give_one_run() {
    let world = World::new().await;
    balances(&world, &[("a", "cash", 100)]).await;
    let (one, two) = tokio::join!(
        ask(&world, "trial_balance", &BASE),
        ask(&world, "trial_balance", &BASE)
    );
    assert_eq!(one.unwrap().id, two.unwrap().id);
    assert_eq!(world.count("SELECT count(*) FROM report.run"), 1);
    let key = world.key();
    let call = || staff_with_key::<op::RequestReport>(MAKER, &BASE, &key);
    let first = change!(world, request_report, call(), request("trial_balance", DAY)).unwrap();
    let again = change!(world, request_report, call(), request("trial_balance", DAY)).unwrap();
    assert_eq!(first, again);
    general(
        change!(world, request_report, call(), request("fee_income", DAY)),
        GeneralError::KeyReused,
    );
}

// Verifies: RPT-026, RPT-040.
#[tokio::test]
async fn a_report_needs_its_rights_at_the_request_and_at_the_download() {
    let world = World::new().await;
    balances(&world, &[("a", "cash", 100)]).await;
    let view = ["wallet.report.view"];
    let no_finance = ["wallet.report.view", "wallet.report.confidential"];
    for permissions in [&view[..], &no_finance[..]] {
        refused(
            ask(&world, "trial_balance", permissions).await,
            ReportError::ReportNotPermitted,
        );
    }
    let run = ask(&world, "trial_balance", &BASE).await.unwrap();
    world.work().await;
    refused(
        fetch(&world, CHECKER, &view, run.id, 0).await,
        ReportError::ReportNotPermitted,
    );
    // Another area than the own one.
    world.fakes.areas.lock().unwrap().clear();
    refused(
        fetch(&world, CHECKER, &BASE, run.id, 0).await,
        ReportError::ReportNotPermitted,
    );
    let list = world.staff::<op::ListReports>(CHECKER, &BASE);
    let request = ListReportsRequest {
        page_size: None,
        page_token: None,
    };
    let listed = read!(world, list_reports, list, request).unwrap();
    assert_eq!(listed.reports, Vec::new());
    assert!(
        listed
            .definitions
            .iter()
            .all(|d| d.code.as_str() != "trial_balance")
    );
    general(
        ask(&world, "suspicious_activity", &BASE).await,
        GeneralError::NotFound,
    );
    general(ask(&world, "no_such", &BASE).await, GeneralError::NotFound);
    assert_eq!(world.count("SELECT count(*) FROM report.download"), 0);
}

// Verifies: RPT-026, RPT-027.
// Example: RPT-026/a.
#[tokio::test]
async fn personal_columns_need_the_right_and_every_export_is_counted() {
    let world = World::new().await;
    world.settings(|s| {
        let definition = s.definitions.iter_mut().find(|d| d.code == "trial_balance");
        let definition = definition.unwrap();
        definition.code = "movement_list".to_owned();
        definition.data_set = "movements".to_owned();
        definition.kind = reporting::ReportKind::Management;
        definition.columns = vec!["party_id".to_owned(), "amount".to_owned()];
        definition.grouping.clear();
        definition.filters = vec!["party_id".to_owned()];
    });
    let mut context = world.context();
    let fact = crate::world::fact("movements", "m1", DAY, "transfer", 9);
    world.module.take(&mut context, &fact).await.unwrap();
    let now = kit_ids::Instant::from_unix_millis(NOW).unwrap();
    world
        .module
        .covered(&mut context, "movements", now)
        .await
        .unwrap();
    refused(
        ask(&world, "movement_list", &BASE).await,
        ReportError::ReportNotPermitted,
    );
    let mut personal = BASE.to_vec();
    personal.push("wallet.report.personal");
    let run = ask(&world, "movement_list", &personal).await.unwrap();
    world.work().await;
    refused(
        fetch(&world, MAKER, &BASE, run.id, 0).await,
        ReportError::ReportNotPermitted,
    );
    *world.fakes.export_refused.lock().unwrap() = true;
    refused(
        fetch(&world, MAKER, &personal, run.id, 0).await,
        ReportError::ReportNotPermitted,
    );
    *world.fakes.export_refused.lock().unwrap() = false;
    assert!(fetch(&world, MAKER, &personal, run.id, 0).await.is_ok());
    assert_eq!(*world.fakes.exports.lock().unwrap(), [1, 1]);
    assert_eq!(
        world
            .count("SELECT count(*) FROM report.run_request WHERE personal AND reason IS NOT NULL"),
        1
    );
    let filtered = RequestReportRequest {
        parameters: vec![ReportParameter {
            name: Code::parse("category").unwrap(),
            value: Token::parse("x").unwrap(),
        }],
        ..request("movement_list", DAY)
    };
    let admitted = world.staff::<op::RequestReport>(MAKER, &personal);
    general(
        change!(world, request_report, admitted, filtered),
        GeneralError::InvalidRequest {
            field: "parameters",
        },
    );
}

// Verifies: RPT-021, RPT-023.
// Example: RPT-023/a.
#[tokio::test]
async fn a_task_that_stops_leaves_no_file_and_another_finishes() {
    let world = World::new().await;
    balances(&world, &[("a", "cash", 100)]).await;
    world.settings(|s| s.concurrent_runs = 1);
    let run = ask(&world, "trial_balance", &BASE).await.unwrap();
    *world.fakes.puts_left.lock().unwrap() = Some(0);
    let mut context = world.context();
    assert!(world.module.work(&mut context).await.is_err());
    let stopped = run_of(&world, run.id).await;
    assert_eq!(
        (stopped.state, stopped.sha256),
        (ReportState::Running, None)
    );
    general(
        fetch(&world, MAKER, &BASE, run.id, 0).await,
        GeneralError::NotFound,
    );
    *world.fakes.puts_left.lock().unwrap() = None;
    // The one place is taken until the lease has passed.
    assert_eq!(world.module.work(&mut context).await.unwrap(), None);
    world.set_clock(NOW + 1_000_000);
    let done = world.module.work(&mut context).await.unwrap();
    assert_eq!(done, Some((run.id, ReportState::Ready)));
    assert_eq!(world.fakes.files.lock().unwrap().len(), 1);
}

// Verifies: RPT-023.
#[tokio::test]
async fn a_run_fails_when_its_attempts_are_used() {
    let world = World::new().await;
    balances(&world, &[("a", "cash", 100)]).await;
    let run = ask(&world, "trial_balance", &BASE).await.unwrap();
    *world.fakes.puts_left.lock().unwrap() = Some(0);
    let mut context = world.context();
    for attempt in 0..3 {
        world.set_clock(NOW + attempt * 1_000_000);
        assert!(world.module.work(&mut context).await.is_err());
    }
    world.set_clock(NOW + 3_000_000);
    assert_eq!(world.module.work(&mut context).await.unwrap(), None);
    assert_eq!(run_of(&world, run.id).await.state, ReportState::Failed);
    assert_eq!(
        world.count("SELECT count(*) FROM report.kit_outbox WHERE kind = 'report.failed.v1'"),
        1
    );
}

// Verifies: RPT-022, RPT-025.
#[tokio::test]
async fn only_the_requester_cancels_and_a_file_ends_after_its_time() {
    let world = World::new().await;
    balances(&world, &[("a", "cash", 100)]).await;
    let run = ask(&world, "trial_balance", &BASE).await.unwrap();
    let cancel = CancelReportRequest { report_id: run.id };
    let other = world.staff::<op::CancelReport>(CHECKER, &BASE);
    general(
        change!(world, cancel_report, other, cancel.clone()),
        GeneralError::NotFound,
    );
    let own = world.staff::<op::CancelReport>(MAKER, &BASE);
    let answer = change!(world, cancel_report, own, cancel).unwrap();
    assert_eq!(answer.report.state, ReportState::Cancelled);
    world.work().await;
    assert!(world.fakes.files.lock().unwrap().is_empty());

    let run = ask(&world, "trial_balance", &BASE).await.unwrap();
    world.work().await;
    let mut context = world.context();
    assert_eq!(world.module.expire(&mut context).await.unwrap(), 0);
    world.set_clock(NOW + 31 * DAY_MILLIS);
    refused(
        fetch(&world, MAKER, &BASE, run.id, 0).await,
        ReportError::FileExpired,
    );
    assert_eq!(world.module.expire(&mut context).await.unwrap(), 1);
    assert!(world.fakes.files.lock().unwrap().is_empty());
}

// Verifies: RPT-028.
#[tokio::test]
async fn a_scheduled_report_goes_only_to_receivers_who_still_hold_the_rights() {
    let world = World::new().await;
    balances(&world, &[("a", "cash", 100)]).await;
    let [maker, checker] = [MAKER, CHECKER].map(|s| kit_ids::StaffId::parse(s).unwrap());
    world.settings(|s| {
        let definition = s.definitions.iter_mut().find(|d| d.code == "trial_balance");
        definition.unwrap().receivers = vec![maker, checker];
        let day = BusinessDate::parse(DAY).unwrap();
        s.scheduled = vec![Scheduled {
            definition_code: "trial_balance".to_owned(),
            from: day,
            to: day,
        }];
    });
    for permission in ["wallet.report.view", "wallet.report.confidential"] {
        let right = (MAKER.to_owned(), permission.to_owned());
        world.fakes.rights.lock().unwrap().push(right);
    }
    let mut context = world.context();
    assert_eq!(world.module.schedule(&mut context).await.unwrap(), 0);
    assert_eq!(world.module.schedule(&mut context).await.unwrap(), 0);
    let done = world.module.work(&mut context).await.unwrap().unwrap();
    assert_eq!(world.module.work(&mut context).await.unwrap(), None);
    let alerts = world.fakes.alerts.lock().unwrap().clone();
    assert_eq!(
        alerts,
        [
            Alert::ReportFor(maker, done.0),
            Alert::ReceiverRemoved(checker, done.0)
        ]
    );
}

// Verifies: RPT-002, RPT-027.
#[tokio::test]
async fn a_report_covers_one_period_and_copies_no_person_it_does_not_show() {
    let world = World::new().await;
    let mut context = world.context();
    let fact = crate::world::fact("movements", "m1", DAY, "transfer", 9);
    world.module.take(&mut context, &fact).await.unwrap();
    let now = kit_ids::Instant::from_unix_millis(NOW).unwrap();
    world
        .module
        .covered(&mut context, "movements", now)
        .await
        .unwrap();
    world.settings(|s| {
        let mut definition = s.definitions[0].clone();
        definition.code = "movement_totals".to_owned();
        definition.data_set = "movements".to_owned();
        definition.kind = reporting::ReportKind::Management;
        s.definitions.push(definition);
    });
    let admitted = world.staff::<op::RequestReport>(MAKER, &BASE);
    let longer = RequestReportRequest {
        period_from: BusinessDate::parse("2026-11-01").unwrap(),
        ..request("movement_totals", DAY)
    };
    general(
        change!(world, request_report, admitted, longer),
        GeneralError::InvalidRequest { field: "period_to" },
    );
    ask(&world, "movement_totals", &BASE).await.unwrap();
    world.work().await;
    assert_eq!(world.count("SELECT count(*) FROM report.run_line"), 1);
    assert_eq!(
        world.count("SELECT count(*) FROM report.run_line WHERE party_id IS NOT NULL"),
        0
    );
}

// Verifies: RPT-025. A file that stops between its parts leaves rows that name what is in the
// store; it is deleted there first, and only a store that confirmed takes the row away. Under
// another run a reference gives nothing, and a changed part is not handed out.
#[tokio::test]
async fn a_part_that_no_run_keeps_is_deleted_and_a_changed_part_is_not_given() {
    let world = World::new().await;
    balances(&world, &[("a", "cash", 1)]).await;
    // The process ends after the row and before the store confirms; the run is then stopped.
    let left = ask(&world, "trial_balance", &BASE).await.unwrap();
    *world.fakes.puts_left.lock().unwrap() = Some(0);
    let mut context = world.context();
    let _failed = world.module.run_due(&mut context).await;
    *world.fakes.puts_left.lock().unwrap() = None;
    let cancel = CancelReportRequest { report_id: left.id };
    let own = world.staff::<op::CancelReport>(MAKER, &BASE);
    let _stopped = change!(world, cancel_report, own, cancel);

    let run = ask(&world, "trial_balance", &BASE).await.unwrap();
    world.work().await;
    let (key, sealed) = {
        let files = world.fakes.files.lock().unwrap();
        let (key, sealed) = files.iter().next().unwrap();
        (key.clone(), sealed.clone())
    };
    let other = reporting::Files::get(&*world.fakes, "another", &key.0);
    assert!(other.await.is_err());
    let mut changed = sealed.clone();
    changed.push(0);
    world
        .fakes
        .files
        .lock()
        .unwrap()
        .insert(key.clone(), changed);
    assert!(fetch(&world, MAKER, &BASE, run.id, 0).await.is_err());
    world.fakes.files.lock().unwrap().insert(key, sealed);
    assert!(fetch(&world, MAKER, &BASE, run.id, 0).await.is_ok());

    world.set_clock(NOW + 2 * 3_600_000);
    let rows = "SELECT count(*) FROM report.part WHERE NOT removed";
    let count = || world.db.psql("postgres", &[rows]).unwrap();
    let before = count();
    *world.fakes.store_away.lock().unwrap() = true;
    assert!(world.module.expire(&mut context).await.is_err());
    assert_eq!(count(), before);
    *world.fakes.store_away.lock().unwrap() = false;
    assert_eq!(world.module.expire(&mut context).await.unwrap(), 0);
    assert_eq!(world.module.expire(&mut context).await.unwrap(), 0);
    assert_eq!(count().trim(), "1");
}

// Verifies: RPT-025.
#[tokio::test]
async fn a_download_reads_the_store_after_the_access_record() {
    let world = World::new().await;
    balances(&world, &[("a", "cash", 1)]).await;
    let run = ask(&world, "trial_balance", &BASE).await.unwrap();
    world.work().await;
    let id = run.id;
    *world.fakes.store_away.lock().unwrap() = true;
    let parts = std::mem::take(&mut *world.fakes.files.lock().unwrap());
    assert!(fetch(&world, CHECKER, &BASE, id, 0).await.is_err());
    // The record stands before the store is asked, so a read that fails is still recorded.
    assert_eq!(world.count("SELECT count(*) FROM report.download"), 1);
    *world.fakes.files.lock().unwrap() = parts;
    fetch(&world, CHECKER, &BASE, id, 0).await.unwrap();
}
