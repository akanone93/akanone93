// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Returns, attacked: the maker approves, the file changes after the approval, nothing is
//! known after sending, a second sending, a late return, a failed check.

use kit_contract::{Code, Hash, PersonalNote, Token, UuidText};
use kit_errors::GeneralError;
use reporting::{
    Alert, ApproveSubmissionRequest, CheckRule, Due, GetSubmissionRequest, ListObligationsRequest,
    Obligation, PrepareSubmissionRequest, ReportChannel, ReportError, ReportRun, ReportSubmission,
    ReportSubmissionState, RuleTest, Sent, SubmitReportRequest, op,
};

use crate::runs::{ask, balances, run_of};
use crate::world::{BASE, CHECKER, DAY_MILLIS, MAKER, NOW, Stop, World, change, read, refused};

const DUE: i64 = NOW + 10 * DAY_MILLIS;

async fn world_with_return() -> (World, UuidText, ReportRun) {
    let world = World::new().await;
    world.settings(|s| {
        s.calendar = vec![Obligation {
            code: "monthly_return".to_owned(),
            definition_code: "trial_balance".to_owned(),
            due: vec![Due {
                at: kit_ids::Instant::from_unix_millis(DUE).unwrap(),
                remind_at: kit_ids::Instant::from_unix_millis(DUE - 3 * DAY_MILLIS).unwrap(),
            }],
        }];
    });
    let mut context = world.context();
    assert_eq!(world.module.obligations(&mut context).await.unwrap(), 1);
    assert_eq!(world.module.obligations(&mut context).await.unwrap(), 0);
    let admitted = world.staff::<op::ListObligations>(MAKER, &BASE);
    let request = ListObligationsRequest {
        page_size: None,
        page_token: None,
    };
    let listed = read!(world, list_obligations, admitted, request).unwrap();
    let id = listed.submissions[0].id.clone();
    let run = ready(&world, 100).await;
    (world, id, run)
}

async fn ready(world: &World, amount: i64) -> ReportRun {
    balances(world, &[("a", "cash", amount)]).await;
    let run = ask(world, "trial_balance", &BASE).await.unwrap();
    world.work().await;
    run_of(world, run.id).await
}

async fn prepare(world: &World, id: &UuidText, run: &ReportRun) -> Result<ReportSubmission, Stop> {
    let admitted = world.staff::<op::PrepareSubmission>(MAKER, &BASE);
    let request = PrepareSubmissionRequest {
        submission_id: id.clone(),
        report_id: run.id,
    };
    change!(world, prepare_submission, admitted, request).map(|a| a.submission)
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

fn sending(id: &UuidText, hash: &Hash, channel: ReportChannel) -> SubmitReportRequest {
    SubmitReportRequest {
        submission_id: id.clone(),
        sha256: hash.clone(),
        channel,
        hand_over_reference: None,
        late_reason: None,
    }
}

async fn submit(world: &World, request: SubmitReportRequest) -> Result<ReportSubmission, String> {
    let admitted = world.staff::<op::SubmitReport>(CHECKER, &BASE);
    let mut context = world.context();
    reporting::ReportApi::submit_report(&world.module, &mut context, &admitted, request)
        .await
        .map(|a| a.submission)
        .map_err(|halt| format!("{halt:?}"))
}

fn state_refusal(result: Result<ReportSubmission, String>) {
    let text = result.unwrap_err();
    assert!(text.contains("SUBMISSION_STATE"), "{text}");
}

// Verifies: RPT-032, RPT-033, RPT-034.
// Example: RPT-034/a.
#[tokio::test]
async fn a_return_is_approved_by_another_and_reaches_the_authority_once() {
    let (world, id, run) = world_with_return().await;
    let hash = run.sha256.clone().unwrap();
    prepare(&world, &id, &run).await.unwrap();
    refused(
        approve(&world, MAKER, &id, &hash).await,
        ReportError::ReportNotPermitted,
    );
    let other = Hash::parse(&"c".repeat(64)).unwrap();
    refused(
        approve(&world, CHECKER, &id, &other).await,
        ReportError::SubmissionState,
    );
    state_refusal(submit(&world, sending(&id, &hash, ReportChannel::Connector)).await);
    approve(&world, CHECKER, &id, &hash).await.unwrap();
    state_refusal(submit(&world, sending(&id, &other, ReportChannel::Connector)).await);
    world.fakes.answers.lock().unwrap().push(Sent::Unknown);
    let sent = submit(&world, sending(&id, &hash, ReportChannel::Connector)).await;
    assert_eq!(sent.unwrap().state, ReportSubmissionState::Sending);
    // While nothing is known, the file is neither sent anew nor exchanged.
    state_refusal(submit(&world, sending(&id, &hash, ReportChannel::Connector)).await);
    refused(
        prepare(&world, &id, &run).await,
        ReportError::SubmissionState,
    );
    world.set_clock(NOW + 3_600_000);
    world.fakes.answers.lock().unwrap().push(Sent::NotSent);
    let mut context = world.context();
    assert_eq!(world.module.resend(&mut context).await.unwrap(), 1);
    assert_eq!(world.module.resend(&mut context).await.unwrap(), 0);
    assert_eq!(world.module.resend(&mut context).await.unwrap(), 0);
    let sent = world.fakes.sent.lock().unwrap().clone();
    assert_eq!(sent.len(), 3);
    assert!(sent.iter().all(|one| *one == sent[0]));
    let alerts = world.fakes.alerts.lock().unwrap().clone();
    assert_eq!(alerts, [Alert::NoReceipt("monthly_return".to_owned())]);
    state_refusal(submit(&world, sending(&id, &hash, ReportChannel::Connector)).await);
    assert_eq!(
        world.count("SELECT count(*) FROM report.kit_outbox WHERE kind = 'report.submitted.v1'"),
        1
    );
    // A submitted file is kept beyond its lifetime (RPT-036).
    world.set_clock(NOW + 400 * DAY_MILLIS);
    assert_eq!(world.module.expire(&mut context).await.unwrap(), 0);
}

// Verifies: RPT-032.
// Example: RPT-032/a.
#[tokio::test]
async fn a_changed_file_needs_a_new_approval() {
    let (world, id, run) = world_with_return().await;
    let old = run.sha256.clone().unwrap();
    prepare(&world, &id, &run).await.unwrap();
    approve(&world, CHECKER, &id, &old).await.unwrap();
    world.set_clock(NOW + DAY_MILLIS);
    let newer = ready(&world, 101).await;
    let new = newer.sha256.clone().unwrap();
    for hash in [&old, &new] {
        state_refusal(submit(&world, sending(&id, hash, ReportChannel::Connector)).await);
    }
    refused(
        prepare(&world, &id, &run).await,
        ReportError::SubmissionState,
    );
    let prepared = prepare(&world, &id, &newer).await.unwrap();
    assert_eq!(
        (prepared.state, prepared.attempt),
        (ReportSubmissionState::Prepared, 2)
    );
    state_refusal(submit(&world, sending(&id, &new, ReportChannel::Connector)).await);
    assert!(world.fakes.sent.lock().unwrap().is_empty());
}

// Verifies: RPT-031.
#[tokio::test]
async fn a_failed_check_is_shown_with_its_line_and_blocks_the_approval() {
    let (world, id, run) = world_with_return().await;
    prepare(&world, &id, &run).await.unwrap();
    // The rule of the country pack comes before the approval.
    world.settings(|s| {
        s.rules = vec![CheckRule {
            code: "no_cash".to_owned(),
            test: RuleTest::NoCategory("cash".to_owned()),
        }];
        let definition = s.definitions.iter_mut().find(|d| d.code == "trial_balance");
        definition.unwrap().checks = vec!["no_cash".to_owned()];
    });
    world.set_clock(NOW + DAY_MILLIS);
    let blocked = ready(&world, 102).await;
    let reason = blocked
        .reason_code
        .clone()
        .map(|c: Code| c.as_str().to_owned());
    assert_eq!(reason.as_deref(), Some("no_cash_line_1"));
    refused(
        prepare(&world, &id, &blocked).await,
        ReportError::CheckRuleFailed,
    );
    let admitted = world.staff::<op::GetSubmission>(MAKER, &BASE);
    let request = GetSubmissionRequest {
        submission_id: id.clone(),
    };
    let shown = read!(world, get_submission, admitted, request.clone()).unwrap();
    assert!(shown.submission.checks.is_empty() || shown.submission.checks[0].passed);
    let only = world.staff::<op::GetSubmission>(MAKER, &["wallet.report.suspicious"]);
    crate::world::general(
        read!(world, get_submission, only, request),
        GeneralError::NotFound,
    );
}

// Verifies: RPT-033, RPT-035.
// Example: RPT-035/a.
#[tokio::test]
async fn a_late_return_is_marked_told_and_sent_with_a_reason_and_proof() {
    let (world, id, run) = world_with_return().await;
    let hash = run.sha256.clone().unwrap();
    let mut context = world.context();
    world.set_clock(DUE - DAY_MILLIS);
    world.module.watch(&mut context).await.unwrap();
    world.module.watch(&mut context).await.unwrap();
    world.set_clock(DUE + 1);
    world.module.watch(&mut context).await.unwrap();
    let alerts = world.fakes.alerts.lock().unwrap().clone();
    let code = "monthly_return".to_owned();
    assert_eq!(alerts, [Alert::DueSoon(code.clone()), Alert::Overdue(code)]);
    assert_eq!(
        world.count("SELECT count(*) FROM report.kit_outbox WHERE kind = 'report.overdue.v1'"),
        1
    );
    prepare(&world, &id, &run).await.unwrap();
    approve(&world, CHECKER, &id, &hash).await.unwrap();
    let mut request = sending(&id, &hash, ReportChannel::Download);
    request.hand_over_reference = Some(Token::parse("HO1").unwrap());
    let without = submit(&world, request.clone()).await.unwrap_err();
    assert!(without.contains("WLT-0002"), "{without}");
    request.late_reason = Some(PersonalNote::parse("the office was shut".to_owned()).unwrap());
    // Nobody fetched the file, so nothing was handed over.
    state_refusal(submit(&world, request.clone()).await);
    let admitted = world.staff::<op::DownloadReport>(CHECKER, &BASE);
    let fetch = reporting::DownloadReportRequest {
        report_id: run.id,
        position: 0,
    };
    change!(world, download_report, admitted, fetch).unwrap();
    let done = submit(&world, request).await.unwrap();
    assert_eq!(done.state, ReportSubmissionState::Submitted);
    assert_eq!(done.receipt_ref.unwrap().as_str(), "HO1");
    assert_eq!(
        world.count("SELECT count(*) FROM report.submission WHERE late_reason IS NOT NULL"),
        1
    );
}

// Verifies: RPT-031.
#[tokio::test]
async fn a_filtered_report_is_no_return() {
    let (world, id, _) = world_with_return().await;
    let admitted = world.staff::<op::RequestReport>(MAKER, &BASE);
    let filtered = reporting::RequestReportRequest {
        parameters: vec![reporting::ReportParameter {
            name: Code::parse("category").unwrap(),
            value: Token::parse("due").unwrap(),
        }],
        ..crate::runs::request("trial_balance", crate::runs::DAY)
    };
    balances(&world, &[("a", "cash", 1), ("b", "due", 2)]).await;
    let run = change!(world, request_report, admitted, filtered)
        .unwrap()
        .report;
    world.work().await;
    let run = run_of(&world, run.id).await;
    refused(
        prepare(&world, &id, &run).await,
        ReportError::SubmissionState,
    );
}
