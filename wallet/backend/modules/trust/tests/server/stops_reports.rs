// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Warnings, reports and the closure, each stopped at every step boundary.

use kit_contract::Caller;
use kit_contract::shared::closure::{self, ClosureParticipant};
use kit_contract::testing::admitted;
use kit_ids::{CaseId, QuoteId};
use trust::{
    AnswerWarningRequest, GetWarningRequest, QuoteFacts, TrustApi, TrustReportKind,
    TrustReportResult, TrustWarningAnswer, TrustWarningCode, op,
};

use crate::report::{inside, outside, payment, request};
use crate::report_keep::{fresh, keeping};
use crate::stops::at_every_boundary;
use crate::stops_flows::{ask, end, expect, resume, same};
use crate::world::{OTHER, OWNER, PERSON, World, party, person};

// Verifies: TRS-040, TRS-042, VER-050.
#[tokio::test]
async fn an_answer_to_a_warning_reaches_the_decider_once_wherever_it_stops() {
    const QUOTE: &str = "qte_01m8qedc00e008000000000001";
    let prepare = async || {
        let world = World::new().await;
        let facts = QuoteFacts {
            party: party(PERSON),
            warnings: vec!["fake_bank_employee".to_owned()],
            until: kit_ids::Instant::parse("2100-01-01T00:00:00.000Z").unwrap(),
        };
        let quote = QuoteId::parse(QUOTE).unwrap();
        world
            .stub
            .state()
            .quotes
            .as_mut()
            .unwrap()
            .insert(quote, facts);
        world.stub.state().payments = Some(1_000);
        world
    };
    let work = async |world: &World| {
        let quote_id = QuoteId::parse(QUOTE).unwrap();
        ask!(
            world,
            GetWarning,
            get_warning,
            OWNER,
            14,
            GetWarningRequest { quote_id }
        );
        world.force(
            "warning_answer",
            "UPDATE trust.warning_answer SET shown_at = shown_at - interval '1 min'",
        );
        let request = AnswerWarningRequest {
            quote_id,
            warning: TrustWarningCode::FakeBankEmployee,
            answer: Some(TrustWarningAnswer::ToldBySomeone),
            language: kit_contract::Language::parse("en").unwrap(),
            text_version: kit_contract::Hash::parse(&"0".repeat(64)).unwrap(),
        };
        ask!(world, AnswerWarning, answer_warning, OWNER, 15, request);
        resume(world).await;
    };
    let reached = at_every_boundary(prepare, work, end).await;
    expect(
        &reached,
        &["warnings_of 1", "hand_on 1", "hand_on 2", "hand_on 3"],
    );
}

// Verifies: TRS-050, TRS-056, TRS-058, VER-050.
#[tokio::test]
async fn a_report_keeps_cases_and_releases_once_wherever_it_stops() {
    let prepare = async || {
        let world = keeping().await;
        world.pays(1, fresh(&world));
        world.pays(2, payment(PERSON, outside()));
        world.pays(3, payment(PERSON, inside(OTHER)));
        world
    };
    let work = async |world: &World| {
        let mut asked = request(TrustReportKind::Tricked, &[1, 2]);
        asked.keep_amount = true;
        let made = ask!(
            world,
            ReportFraud,
            report_fraud,
            OWNER.approving(1),
            16,
            asked
        );
        let report_id = made.report.report_id;
        resume(world).await;
        let more = trust::AddToReportRequest {
            report_id,
            movement_ids: vec![crate::report::movement(3)],
            answers: Vec::new(),
            note: None,
            keep_amount: false,
        };
        ask!(world, AddToReport, add_to_report, OWNER, 17, more);
        resume(world).await;
        world.decide(report_id, TrustReportResult::Confirmed).await;
        resume(world).await;
        world.force(
            "fraud_report",
            "UPDATE trust.fraud_report SET close_check_at = now() WHERE state = 'decided'",
        );
        resume(world).await;
    };
    let reached = at_every_boundary(prepare, work, end).await;
    expect(
        &reached,
        &[
            "claim 1",
            "open 1",
            "run_report_steps 1",
            "run_report_steps 2",
            "record_report 1",
            "add_facts 1",
            "case_closed 1",
            "run_report_ends 1",
            "finish 1",
        ],
    );
}

// Verifies: TRS-059, TRS-085, VER-050.
#[tokio::test]
async fn a_withdrawal_and_a_closure_stopped_anywhere_happen_once() {
    let prepare = async || {
        let world = World::new().await;
        world.pays(1, payment(PERSON, outside()));
        world
    };
    let work = async |world: &World| {
        let asked = request(TrustReportKind::Tricked, &[1]);
        let made = ask!(world, ReportFraud, report_fraud, OWNER, 18, asked);
        let withdraw = trust::WithdrawReportRequest {
            report_id: made.report.report_id,
        };
        ask!(world, WithdrawReport, withdraw_report, OWNER, 19, withdraw);
        resume(world).await;
        let close = closure::CloseRequest {
            party_id: party(PERSON),
            closure_id: CaseId::parse("cas_01m8qedc00e008000000000001").unwrap(),
        };
        let ask = admitted::<closure::op::Close>(Caller::System).unwrap();
        let mut context = world.context();
        world.module.close(&mut context, &ask, close).await.unwrap();
    };
    let reached = at_every_boundary(prepare, work, end).await;
    expect(&reached, &["withdraw 1", "close_party 1"]);
}
