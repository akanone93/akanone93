// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Later facts and the withdrawal of a report.

use kit_flow::{Boundary, Moment};
use std::sync::Arc;

use kit_contract::{Admitted, Evidence};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::PartyId;

use crate::change::{Given, spend};
use crate::fault::Fault;
use crate::module::{TrustModule, row};
use crate::once::Once;
use crate::ports::Ports;
use crate::queries::{
    EndPending, FreePayments, InsertFact, JoinReports, LockReports, OthersReport, ReleaseHeld,
    ReopenReport, ReportKept, ReportPayments, ReportRows, Withdraw, WithdrawnBy,
};
use crate::report::{AT_ONCE, Payment, keep_payments, keep_steps, seconds};
use crate::report_keep::{Keep, ask_keep};
use crate::report_plan::{WHOLE, of_payments, step};
use crate::view::coded;
use crate::{
    AddToReportRequest, AddToReportResponse, TrustError, TrustReportKind, WithdrawReportRequest,
    WithdrawReportResponse, op,
};

const ADD: &str = "trust.AddToReport";
const WITHDRAW: &str = "trust.WithdrawReport";

/// Later facts of one report.
struct Facts {
    report: RowId,
    party: PartyId,
    request: String,
    payments: Vec<Payment>,
    sealed: Option<Vec<u8>>,
    deadline: i64,
    keep: Keep,
}

/// Adds the facts to an open report, or opens it again within 30 days of its decision.
async fn add(tx: &mut Tx<'_>, keys: &crate::Keys, facts: &Facts) -> Result<(), Fault> {
    let id = facts.report;
    tx.lock::<LockReports>(&[id]).await?;
    let found = tx.all::<ReportRows>((&[id][..],)).await?;
    let found = found.first().ok_or_else(Fault::not_found)?;
    let kind = coded(TrustReportKind::ALL, TrustReportKind::code, &found.3)?;
    let known = tx.all::<ReportPayments>((&[id][..],)).await?;
    let fresh: Vec<Payment> = facts
        .payments
        .iter()
        .filter(|p| !known.iter().any(|k| k.1 == p.0))
        .cloned()
        .collect();
    let reopen = match (found.4.as_str(), found.10) {
        ("open", _) => false,
        // What this request has added before is nothing new.
        ("decided", true) => !fresh.is_empty() || facts.sealed.is_some(),
        _ => return Err(TrustError::ReportNotPossible.into()),
    };
    if reopen {
        tx.run::<ReopenReport>((id, facts.deadline)).await?;
    }
    keep_payments(tx, keys, (id, facts.party), &fresh).await?;
    let mut steps = of_payments(kind, &fresh);
    if reopen {
        steps.push(step("case", &WHOLE, "repeating", None));
    }
    if let Some(sealed) = &facts.sealed {
        let kept = tx
            .optional::<InsertFact>((id, &facts.request, sealed))
            .await?;
        if let Some((fact,)) = kept
            && !reopen
        {
            steps.push(step("evidence", fact.as_bytes(), "repeating", None));
        }
    } else if !reopen && !fresh.is_empty() {
        let mark = fresh.first().map_or(WHOLE, |p| *p.0.as_bytes());
        steps.push(step("evidence", &mark, "repeating", None));
    }
    keep_steps(tx, id, &steps).await?;
    // Keeping may be asked later, also for a payment that the report names already.
    let asked: Vec<Payment> = facts.payments.iter().chain(&fresh).cloned().collect();
    ask_keep(tx, id, &asked, &facts.keep).await?;
    if !fresh.is_empty() {
        tx.run::<JoinReports>((id,)).await?;
    }
    Ok(())
}

/// Takes the report back, frees its payments and tells `risk`.
async fn take_back(
    tx: &mut Tx<'_>,
    id: RowId,
    request: &str,
    given: Option<&Given>,
) -> Result<(), Fault> {
    tx.lock::<LockReports>(&[id]).await?;
    let by = tx.optional::<WithdrawnBy>((id,)).await?;
    if by.and_then(|(by,)| by).as_deref() == Some(request) {
        return Ok(());
    }
    let found = tx.all::<ReportRows>((&[id][..],)).await?;
    let found = found.first().ok_or_else(Fault::not_found)?;
    if found.4 != "open" {
        return Err(TrustError::ReportNotPossible.into());
    }
    let others = tx.optional::<OthersReport>((id,)).await?;
    if others.is_none_or(|(others,)| others) {
        return Err(TrustError::ReportInWork.into());
    }
    let kept = tx.all::<ReportKept>((&[id][..],)).await?;
    if kept
        .iter()
        .any(|k| matches!(k.2.as_str(), "asked" | "kept"))
    {
        let given = given.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
        spend(tx, given, "report_withdraw").await?;
    }
    tx.run::<Withdraw>((id, request)).await?;
    tx.run::<FreePayments>((id,)).await?;
    tx.run::<EndPending>((id,)).await?;
    tx.run::<ReleaseHeld>((id,)).await?;
    keep_steps(tx, id, &[step("withdraw_case", &WHOLE, "repeating", None)]).await
}

impl<P: Ports> TrustModule<P> {
    pub(crate) async fn add_facts(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AddToReport>,
        request: AddToReportRequest,
    ) -> Result<AddToReportResponse, Fault> {
        let principal = admitted.principal();
        let loaded = self.own_report(ctx, principal, request.report_id).await?;
        let found = loaded.rows.first().ok_or_else(Fault::not_found)?;
        let (id, party) = (found.0, crate::module::party_of(found.2)?);
        let once = Once::of(&self.keys, admitted, &request, &party.to_string())?;
        if let Some(first) = self.claim(ctx, &once, ADD).await? {
            return Ok(first);
        }
        let done = async {
            let name = once.name();
            let keep = self.keep_wanted(admitted, &request, request.keep_amount);
            let keep = keep.await?;
            let facts = Facts {
                report: id,
                party,
                sealed: self.seal(&name, &request.answers, request.note.as_ref())?,
                request: name,
                payments: self.payments_of(ctx, party, &request.movement_ids).await?,
                deadline: seconds(self.report_settings().await.deadline)?,
                keep,
            };
            let mut facts = facts;
            // Asking later to keep concerns every payment of the report.
            if request.keep_amount && facts.payments.is_empty() {
                let named = loaded.movements(id)?;
                facts.payments = self.payments_of(ctx, party, &named).await?;
            }
            let keys = Arc::clone(&self.keys);
            self.boundaries.step_boundary(Boundary::new(
                "trust.report_change",
                "add_facts 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation(ADD), |tx| {
                let (keys, facts) = (&keys, &facts);
                Box::pin(async move { add(tx, keys, facts).await })
            })
            .await?;
            let limit = self.timing.step.min(AT_ONCE);
            self.run_report_steps(ctx, Some(id), limit).await?;
            Ok(AddToReportResponse {
                report: self.report_now(ctx, id).await?,
            })
        }
        .await;
        self.finish(ctx, &once, ADD, done).await
    }

    pub(crate) async fn withdraw(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::WithdrawReport>,
        request: WithdrawReportRequest,
    ) -> Result<WithdrawReportResponse, Fault> {
        let principal = admitted.principal();
        let loaded = self.own_report(ctx, principal, request.report_id).await?;
        let found = loaded.rows.first().ok_or_else(Fault::not_found)?;
        let party = crate::module::party_of(found.2)?;
        let id = row(request.report_id.to_bytes());
        let once = Once::of(&self.keys, admitted, &request, &party.to_string())?;
        if let Some(first) = self.claim(ctx, &once, WITHDRAW).await? {
            return Ok(first);
        }
        let done = async {
            let name = once.name();
            // Only an approval can give up a kept amount; a session alone gives none.
            let given = match principal.evidence() {
                Evidence::Approval(..) => Some(self.confirmation(admitted, &request).await?),
                _ => None,
            };
            self.boundaries.step_boundary(Boundary::new(
                "trust.report_change",
                "withdraw 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation(WITHDRAW), |tx| {
                let (name, given) = (&name, given.as_ref());
                Box::pin(async move { take_back(tx, id, name, given).await })
            })
            .await?;
            let limit = self.timing.step.min(AT_ONCE);
            self.run_report_steps(ctx, Some(id), limit).await?;
            Ok(WithdrawReportResponse {
                report: self.report_now(ctx, id).await?,
            })
        }
        .await;
        self.finish(ctx, &once, WITHDRAW, done).await
    }
}
