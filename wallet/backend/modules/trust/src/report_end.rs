// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The decision on a report, the end of kept amounts and the closing of reports.

use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{CaseId, FraudReportId};

use crate::fault::Fault;
use crate::module::{TrustModule, party_of, row};
use crate::ports::Ports;
use crate::queries::{
    ArmReleases, ClaimClosing, CloseReport, DecideReport, EndKeeping, LockReports, NoteDecision,
    ReleaseHeld, ReleaseOver, ReportPayments, ReportRows,
};
use crate::report::{AT_ONCE, keep_steps};
use crate::report_plan::{WHOLE, step};
use crate::report_view::report_id;
use crate::sweep::{PAGE_SIZE, SweepFailed};
use crate::tell::tell;
use crate::{TrustEvent, TrustFraudReportDecided, TrustReportKind, TrustReportResult};

const DECIDE: &str = "trust.OnCaseClosed";
const ENDS: &str = "trust.RunReportEnds";

/// Takes the result of the case of a report, once. A case of another report, an earlier case
/// or a report that is not open changes nothing.
async fn decide(
    tx: &mut Tx<'_>,
    id: RowId,
    case: CaseId,
    result: TrustReportResult,
) -> Result<(), Fault> {
    tx.lock::<LockReports>(&[id]).await?;
    let case = RowId::new(case.to_bytes());
    if tx.run::<DecideReport>((id, case, result.code())).await? != 1 {
        return Ok(());
    }
    tx.run::<NoteDecision>((id,)).await?;
    let found = tx.all::<ReportRows>((&[id][..],)).await?;
    let found = found.first().ok_or(Fault::Damaged("report"))?;
    let party = party_of(found.2)?;
    if result == TrustReportResult::Confirmed {
        // `TRS-061`: the payee is blocked for this person, and new secrets are offered.
        let payments = tx.all::<ReportPayments>((&[id][..],)).await?;
        let mut steps: Vec<_> = payments
            .iter()
            .filter(|p| p.2.is_some())
            .map(|p| step("payee_block", p.1.as_bytes(), "repeating", None))
            .collect();
        if found.3 == TrustReportKind::SecretTold.code() {
            steps.push(step("new_pin", &WHOLE, "offered", None));
        }
        keep_steps(tx, id, &steps).await?;
    } else {
        tx.run::<EndKeeping>((id, "not_confirmed")).await?;
        tx.run::<ReleaseHeld>((id,)).await?;
    }
    let event = TrustEvent::FraudReportDecided(TrustFraudReportDecided {
        report_id: report_id(id)?,
        party_id: party,
        result,
    });
    tell(tx, party, event).await
}

impl<P: Ports> TrustModule<P> {
    /// For `risk.caseClosed` of a case of the kind `customer_report`; `report` is its
    /// subject. Delivering it again changes nothing.
    ///
    /// # Errors
    /// [`SweepFailed`] if nothing could be saved: the event is delivered again.
    pub async fn case_closed(
        &self,
        ctx: &mut Context,
        report: FraudReportId,
        case: CaseId,
        result: TrustReportResult,
    ) -> Result<(), SweepFailed> {
        let id = row(report.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "trust.report_end",
            "case_closed 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(DECIDE), |tx| {
            Box::pin(async move { decide(tx, id, case, result).await })
        })
        .await
        .map_err(|_: Fault| SweepFailed)?;
        // A kept amount is freed at once (`TRS-058`); what fails now the sweep repeats.
        let limit = self.timing.step.min(AT_ONCE);
        let run = self.run_report_steps(ctx, Some(id), limit).await;
        run.map(drop).map_err(|_| SweepFailed)
    }

    /// Notes what is to be freed because its time is over, and closes the decided reports
    /// whose money, disputes and recalls have an end.
    pub(crate) async fn run_report_ends(&self, ctx: &mut Context) -> Result<usize, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "trust.report_end",
            "run_report_ends 1",
            Moment::BeforeChange,
        ));
        let closing: Vec<RowId> = ctx
            .transaction_boxed(Cause::operation(ENDS), |tx| {
                Box::pin(async move {
                    let over = tx.take::<ReleaseOver>((PAGE_SIZE,)).await?;
                    let (reports, movements): (Vec<RowId>, Vec<RowId>) = over.into_iter().unzip();
                    tx.run::<ArmReleases>((&reports[..], &movements[..]))
                        .await?;
                    let closing = tx.take::<ClaimClosing>((PAGE_SIZE,)).await?;
                    Ok::<_, Fault>(closing.into_iter().map(|r| r.0).collect())
                })
            })
            .await?;
        for id in &closing {
            let id = *id;
            if self.ask(self.ports.ended(report_id(id)?)).await != Some(true) {
                continue;
            }
            self.boundaries.step_boundary(Boundary::new(
                "trust.report_end",
                "run_report_ends 2",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation(ENDS), |tx| {
                Box::pin(async move {
                    tx.lock::<LockReports>(&[id]).await?;
                    tx.run::<CloseReport>((id,)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(closing.len())
    }
}
