// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Signatures, acceptance, the end of a run and the removal of its files.

use kit_contract::Admitted;
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::MigrationRunId;
use kit_money::Money;
use serde_json::{Value, json};

use crate::common::{Run, caller, locked, row_of, tell, view};
use crate::fault::{DAMAGED, Fault, refusal};
use crate::module::MigrationModule;
use crate::once::Once;
use crate::queries::{
    Accept, AddSignature, Explain, PurgeFiles, PurgeLines, PurgeParts, SetState, Signing,
    WithdrawItems,
};
use crate::{
    AcceptRunRequest, AcceptRunResponse, MigrationError, MigrationEvent, MigrationRunFinished,
    Refusal, SignOpeningBalancesRequest, SignOpeningBalancesResponse, op,
};

/// A run that failed on its totals cannot be signed or accepted (MIG-042).
fn compared(run: &Run) -> Result<(), Fault> {
    if run.state == "failed" && run.failure == "balance_mismatch" {
        return Err(Fault::Own(MigrationError::BalanceMismatch));
    }
    run.require(&["compared"])
}

impl MigrationModule {
    /// One of the two finance persons signs the hash of the totals (MIG-043).
    pub(crate) async fn sign(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SignOpeningBalances>,
        request: SignOpeningBalancesRequest,
    ) -> Result<SignOpeningBalancesResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let id = row_of(request.run_id);
        let run = locked(tx, id).await?;
        compared(&run)?;
        let by = caller(admitted);
        if by == run.prepared_by {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        let (totals, ..) = tx.optional::<Signing>((id,)).await?.ok_or(DAMAGED)?;
        if totals != request.totals_hash.as_str() {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        tx.run::<AddSignature>((id, &by, &totals)).await?;
        let run = view(tx, id).await?;
        once.keep(tx, SignOpeningBalancesResponse { run }).await
    }

    /// Accepts the comparison: every difference explained and two signatures (MIG-003,
    /// MIG-004).
    pub(crate) async fn accept(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AcceptRun>,
        request: AcceptRunRequest,
    ) -> Result<AcceptRunResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let id = row_of(request.run_id);
        let run = locked(tx, id).await?;
        compared(&run)?;
        let by = caller(admitted);
        if by == run.prepared_by {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        let causes: Vec<Value> = request
            .explanations
            .iter()
            .map(|e| json!({"difference": e.difference.as_str(), "cause": e.cause.as_str()}))
            .collect();
        tx.run::<Explain>((id, &Value::from(causes).to_string()))
            .await?;
        let (_, signatures, unexplained, balanced) =
            tx.optional::<Signing>((id,)).await?.ok_or(DAMAGED)?;
        if !balanced {
            return Err(Fault::Own(MigrationError::BalanceMismatch));
        }
        if signatures < 2 || unexplained > 0 {
            return Err(Fault::Own(MigrationError::RunState));
        }
        tx.run::<Accept>((id, &by)).await?;
        let run = view(tx, id).await?;
        once.keep(tx, AcceptRunResponse { run }).await
    }

    /// Finishes an accepted run once account 1200 is cleared. Otherwise the run stays
    /// accepted and what is left is returned, to be reported (MIG-044).
    ///
    /// # Errors
    ///
    /// `WLT-2600` for a run that is not accepted, or an error of the database or a module.
    pub async fn finish(
        &self,
        ctx: &mut Context,
        run_id: MigrationRunId,
    ) -> Result<Vec<Money>, Refusal<MigrationError>> {
        self.finishing(ctx, run_id).await.map_err(refusal)
    }

    pub(crate) async fn finishing(
        &self,
        ctx: &mut Context,
        run_id: MigrationRunId,
    ) -> Result<Vec<Money>, Fault> {
        let id = row_of(run_id);
        let cause = || Cause::operation("migration.Finish");
        let boundary = Boundary::new("migration.Finishing", "store2", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let environment = ctx
            .transaction_boxed(cause(), |tx| {
                Box::pin(async move {
                    let run = locked(tx, id).await?;
                    run.require(&["accepted"])?;
                    Ok::<_, Fault>(run.environment)
                })
            })
            .await?;
        let owners = self.environments.of(&environment);
        let owners = owners.ok_or(Fault::General(GeneralError::FeatureDisabled))?;
        let rest = owners.uncleared(run_id).await.map_err(|_| Fault::down())?;
        let rest: Vec<Money> = rest.into_iter().filter(|m| m.minor_units() != 0).collect();
        if !rest.is_empty() {
            return Ok(rest);
        }
        let boundary = Boundary::new("migration.Finishing", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(cause(), |tx| {
            Box::pin(async move {
                let run = locked(tx, id).await?;
                run.require(&["accepted"])?;
                tx.run::<SetState>((id, "finished", None)).await?;
                tx.run::<WithdrawItems>((id,)).await?;
                let shown = view(tx, id).await?;
                let event = MigrationRunFinished {
                    run_id,
                    r#use: shown.r#use,
                    state: shown.state,
                    counts: shown.counts,
                };
                tell(tx, &run, run_id, MigrationEvent::RunFinished(event)).await?;
                Ok::<_, Fault>(Vec::new())
            })
        })
        .await
    }

    /// Removes the content of the files of runs that ended longer ago than the retention
    /// (MIG-016). Hashes, counts and reasons stay.
    ///
    /// # Errors
    ///
    /// An error of the database.
    pub async fn purge(&self, ctx: &mut Context) -> Result<(), Refusal<MigrationError>> {
        let days = i32::try_from(self.settings.file_retention_days()).unwrap_or(i32::MAX);
        let boundary = Boundary::new("migration.Purge", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("migration.Purge"), |tx| {
            Box::pin(async move {
                tx.run::<PurgeParts>((days,)).await?;
                tx.run::<PurgeLines>((days,)).await?;
                tx.run::<PurgeFiles>((days,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
        .map_err(refusal)
    }
}
