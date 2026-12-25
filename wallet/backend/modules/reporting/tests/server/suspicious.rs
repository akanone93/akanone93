// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reports of suspicion, attacked: by somebody without the right or about themselves, by a
//! second preparation, a changed file, a second sending and by the role of the module.

use kit_contract::{Halt, Hash, UuidText};
use kit_errors::GeneralError;
use reporting::{
    Alert, ApproveSubmissionRequest, CancelReportRequest, DownloadReportRequest, GetReportRequest,
    GetSubmissionRequest, ListObligationsRequest, ListReportsRequest, PrepareSubmissionRequest,
    PrepareSuspiciousReportRequest, ReportChannel, ReportError, ReportRun, ReportSubmission,
    ReportSubmissionState, Sent, SubmitReportRequest, op,
};

use crate::world::{
    BASE, CHECKER, DAY_MILLIS, MAKER, NOW, SECOND, Stop, World, change, general, read, refused,
};

const CASE: &str = "cas_01m8qedc00e008000000000001";
const OTHER: &str = "cas_01m8qedc00e008000000000002";
const GROUP: [&str; 4] = [
    "wallet.report.suspicious",
    "wallet.report.view",
    "wallet.report.regulatory.approve",
    "wallet.report.regulatory.send",
];

async fn world() -> World {
    let world = World::new().await;
    let cases = [CASE, OTHER].map(str::to_owned);
    world.fakes.suspicions.lock().unwrap().extend(cases);
    let mut rights = world.fakes.rights.lock().unwrap();
    for who in [CHECKER, SECOND, MAKER] {
        rights.push((who.to_owned(), "wallet.report.suspicious".to_owned()));
    }
    drop(rights);
    world
}

async fn prepare(world: &World, who: &str, case: &str) -> Result<ReportRun, Stop> {
    let admitted = world.staff::<op::PrepareSuspiciousReport>(who, &GROUP);
    let request = PrepareSuspiciousReportRequest {
        case_id: kit_ids::CaseId::parse(case).unwrap(),
    };
    change!(world, prepare_suspicious_report, admitted, request).map(|a| a.report)
}

/// The submission of a report of suspicion has the UUID of its run.
fn submission(run: &ReportRun) -> UuidText {
    let number = u128::from_be_bytes(run.id.to_bytes());
    let hex = format!("{number:032x}");
    let text = format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    );
    UuidText::parse(&text).unwrap()
}

async fn get(
    world: &World,
    who: &str,
    permissions: &[&str],
    id: &UuidText,
) -> Result<ReportSubmission, Stop> {
    let admitted = world.staff::<op::GetSubmission>(who, permissions);
    let request = GetSubmissionRequest {
        submission_id: id.clone(),
    };
    read!(world, get_submission, admitted, request).map(|a| a.submission)
}

async fn approve(
    world: &World,
    who: &str,
    id: &UuidText,
    hash: &Hash,
) -> Result<ReportSubmission, Stop> {
    let admitted = world.staff::<op::ApproveSubmission>(who, &BASE);
    let request = ApproveSubmissionRequest {
        submission_id: id.clone(),
        sha256: hash.clone(),
    };
    change!(world, approve_submission, admitted, request).map(|a| a.submission)
}

async fn send(
    world: &World,
    who: &str,
    id: &UuidText,
    hash: &Hash,
) -> Result<ReportSubmission, Stop> {
    let admitted = world.staff::<op::SubmitReport>(who, &BASE);
    let request = SubmitReportRequest {
        submission_id: id.clone(),
        sha256: hash.clone(),
        channel: ReportChannel::Connector,
        hand_over_reference: None,
        late_reason: None,
    };
    let mut context = world.context();
    let answer =
        reporting::ReportApi::submit_report(&world.module, &mut context, &admitted, request).await;
    answer.map(|a| a.submission).map_err(|halt| {
        Stop::Refused(match halt {
            Halt::Module(error) => error.into(),
            Halt::Passed(refused) => refused.into(),
            Halt::Unknown(unknown) => panic!("{unknown:?}"),
        })
    })
}

// Verifies: RPT-040.
#[tokio::test]
async fn a_report_comes_from_a_case_and_numbers_have_no_gap() {
    let world = world().await;
    let unknown = "cas_01m8qedc00e008000000000009";
    general(
        prepare(&world, MAKER, unknown).await,
        GeneralError::NotFound,
    );
    prepare(&world, MAKER, CASE).await.unwrap();
    // A case has one report, and the refusal keeps no number.
    refused(
        prepare(&world, CHECKER, CASE).await,
        ReportError::SubmissionState,
    );
    prepare(&world, MAKER, OTHER).await.unwrap();
    let numbers = "SELECT string_agg(number, ',' ORDER BY number) FROM report.sar";
    assert_eq!(world.db.ask(numbers), "STR-2026-000001,STR-2026-000002");
    let mut context = world.context();
    world.module.run_due(&mut context).await.unwrap();
    assert_eq!(world.fakes.taken.lock().unwrap().len(), 2);
}

// Verifies: RPT-041, RPT-042.
// Example: RPT-041/a.
#[tokio::test]
async fn for_everybody_else_it_does_not_exist() {
    let world = world().await;
    let run = prepare(&world, MAKER, CASE).await.unwrap();
    let id = submission(&run);
    let all = [
        "wallet.report.view",
        "wallet.report.secret",
        "wallet.report.confidential",
        "wallet.report.personal",
        "wallet.report.finance",
        "wallet.report.regulatory.prepare",
        "wallet.report.regulatory.approve",
        "wallet.report.regulatory.send",
    ];
    let outsider = "stf_01jv000000e00800000000000m";
    let admitted = world.staff::<op::GetReport>(outsider, &all);
    let request = GetReportRequest { report_id: run.id };
    general(
        read!(world, get_report, admitted, request),
        GeneralError::NotFound,
    );
    let admitted = world.staff::<op::CancelReport>(MAKER, &GROUP);
    let request = CancelReportRequest { report_id: run.id };
    general(
        change!(world, cancel_report, admitted, request),
        GeneralError::NotFound,
    );
    let admitted = world.staff::<op::DownloadReport>(outsider, &all);
    let request = DownloadReportRequest {
        report_id: run.id,
        position: 0,
    };
    general(
        change!(world, download_report, admitted, request),
        GeneralError::NotFound,
    );
    let admitted = world.staff::<op::PrepareSubmission>(outsider, &all);
    let request = PrepareSubmissionRequest {
        submission_id: id.clone(),
        report_id: run.id,
    };
    general(
        change!(world, prepare_submission, admitted, request),
        GeneralError::NotFound,
    );
    general(
        get(&world, outsider, &all, &id).await,
        GeneralError::NotFound,
    );
    let hash = Hash::parse(&"0".repeat(64)).unwrap();
    general(
        approve(&world, outsider, &id, &hash).await,
        GeneralError::NotFound,
    );
    general(
        send(&world, outsider, &id, &hash).await,
        GeneralError::NotFound,
    );
    let admitted = world.staff::<op::ListReports>(MAKER, &all);
    let request = ListReportsRequest {
        page_size: None,
        page_token: None,
    };
    let listed = read!(world, list_reports, admitted, request).unwrap();
    assert_eq!(listed.reports, []);
    assert!(
        listed
            .definitions
            .iter()
            .all(|d| d.code.as_str() != "suspicious_activity")
    );
    let admitted = world.staff::<op::ListObligations>(MAKER, &all);
    let request = ListObligationsRequest {
        page_size: None,
        page_token: None,
    };
    let listed = read!(world, list_obligations, admitted, request).unwrap();
    assert_eq!(listed.submissions, []);
    assert_eq!(world.count("SELECT count(*) FROM report.kit_outbox"), 0);
    assert!(world.fakes.alerts.lock().unwrap().is_empty());
    assert!(world.fakes.files.lock().unwrap().is_empty());
}

// Verifies: RPT-041.
#[tokio::test]
async fn a_member_whom_it_concerns_does_not_learn_of_it() {
    let world = world().await;
    let concerned = || world.fakes.concerned.lock().unwrap();
    concerned().push(MAKER.to_owned());
    general(prepare(&world, MAKER, CASE).await, GeneralError::NotFound);
    concerned().clear();
    let run = prepare(&world, MAKER, CASE).await.unwrap();
    let id = submission(&run);
    let hash = get(&world, CHECKER, &GROUP, &id)
        .await
        .unwrap()
        .sha256
        .unwrap();
    for who in [CHECKER, SECOND] {
        *concerned() = vec![who.to_owned()];
        if who == CHECKER {
            general(get(&world, who, &GROUP, &id).await, GeneralError::NotFound);
            general(send(&world, who, &id, &hash).await, GeneralError::NotFound);
        }
        // Neither of the two who approve may be concerned.
        general(
            approve(&world, CHECKER, &id, &hash).await,
            GeneralError::NotFound,
        );
    }
}

// Verifies: RPT-032, RPT-033, RPT-034, RPT-040, RPT-042.
// Example: RPT-034/a.
#[tokio::test]
async fn it_is_approved_for_one_file_and_reaches_the_authority_once() {
    let world = world().await;
    let id = submission(&prepare(&world, MAKER, CASE).await.unwrap());
    let shown = get(&world, CHECKER, &GROUP, &id).await.unwrap();
    assert_eq!(shown.state, ReportSubmissionState::Prepared);
    let hash = shown.sha256.unwrap();
    let wrong = Hash::parse(&"0".repeat(64)).unwrap();
    refused(
        send(&world, CHECKER, &id, &hash).await,
        ReportError::SubmissionState,
    );
    refused(
        approve(&world, CHECKER, &id, &wrong).await,
        ReportError::SubmissionState,
    );
    refused(
        approve(&world, MAKER, &id, &hash).await,
        ReportError::ReportNotPermitted,
    );
    approve(&world, CHECKER, &id, &hash).await.unwrap();
    world.fakes.answers.lock().unwrap().push(Sent::Unknown);
    let sent = send(&world, CHECKER, &id, &hash).await.unwrap();
    assert_eq!(sent.state, ReportSubmissionState::Sending);
    refused(
        send(&world, CHECKER, &id, &hash).await,
        ReportError::SubmissionState,
    );
    world.set_clock(NOW + DAY_MILLIS);
    world.fakes.answers.lock().unwrap().push(Sent::Unknown);
    let mut context = world.context();
    assert_eq!(world.module.resend(&mut context).await.unwrap(), 1);
    assert_eq!(*world.fakes.alerts.lock().unwrap(), [Alert::GroupNoReceipt]);
    assert_eq!(world.module.resend(&mut context).await.unwrap(), 0);
    assert_eq!(world.module.resend(&mut context).await.unwrap(), 0);
    let done = get(&world, CHECKER, &GROUP, &id).await.unwrap();
    assert_eq!(done.state, ReportSubmissionState::Submitted);
    let sent = world.fakes.sent.lock().unwrap();
    assert_eq!(sent.len(), 3);
    assert!(sent.iter().all(|one| *one == sent[0]));
    let file = String::from_utf8(sent[0].1.clone()).unwrap();
    assert!(file.contains("STR-2026-000001") && file.contains(CASE));
    assert_eq!(world.count("SELECT count(*) FROM report.kit_outbox"), 0);
}

// Verifies: RPT-040.
#[tokio::test]
async fn the_database_refuses_a_change_of_the_file_and_a_gap() {
    let world = world().await;
    prepare(&world, MAKER, CASE).await.unwrap();
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), \
                 'report.PrepareSuspiciousReport', '\\x00000000000000000000000000000001', \
                 sha256('b'), 'stf_1', NULL, NULL)";
    for statement in [
        "UPDATE report.sar SET content = '\\x00'",
        "UPDATE report.sar SET sha256 = sha256('x')",
        "UPDATE report.sar SET state = 'submitted', receipt_ref = 'r', submitted_at = now()",
        "UPDATE report.sar SET state = 'approved', approver = preparer",
        "DELETE FROM report.sar",
        "UPDATE report.sar_counter SET last = last + 5",
        "INSERT INTO report.sar_counter (year, last) VALUES (2030, 7)",
    ] {
        let role = "SET LOCAL ROLE report_write";
        world
            .db
            .psql("report", &["BEGIN", cause, role, statement, "COMMIT"])
            .unwrap_err();
    }
}
