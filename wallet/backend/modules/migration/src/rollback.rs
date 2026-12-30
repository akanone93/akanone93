// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Pause, continuation and rollback (MIG-051, MIG-053).

use kit_contract::Admitted;
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::MigrationRunId;
use kit_money::{Currency, Money};

use crate::common::{Run, locked, row_of, tell, view};
use crate::fault::{DAMAGED, Fault};
use crate::module::MigrationModule;
use crate::once::Once;
use crate::ports::{Opening, Owners, PortError};
use crate::queries::{
    BuiltUpon, Created, MarkRemoved, MarkReversed, RemoveRest, SetPaused, SetRolling, SetState,
    SwitchedInRun, ToReverse, WithdrawItems,
};
use crate::secrets::hex;
use crate::{
    MigrationError, MigrationEvent, MigrationRunFinished, PauseRunRequest, PauseRunResponse,
    ResumeRunRequest, ResumeRunResponse, RollbackRunRequest, RollbackRunResponse, op,
};

/// An object that the run made: type, key and ID.
type Made = (i16, String, String, String);

const NOT_POSSIBLE: Fault = Fault::Own(MigrationError::RollbackNotPossible);

/// A run that may still be undone: not accepted (§3.1).
fn undoable(run: &Run) -> Result<(), Fault> {
    if matches!(run.state.as_str(), "accepted" | "finished") {
        return Err(NOT_POSSIBLE);
    }
    run.require(&["running", "failed", "compared"])
}

async fn created(tx: &mut Tx<'_>, id: RowId) -> Result<Vec<Made>, Fault> {
    Ok(tx.all::<Created>((id,)).await?)
}

fn targets(made: &[Made]) -> Vec<String> {
    made.iter().map(|m| m.3.clone()).collect()
}

impl MigrationModule {
    pub(crate) async fn pause(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PauseRun>,
        request: PauseRunRequest,
    ) -> Result<PauseRunResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let id = row_of(request.run_id);
        let run = locked(tx, id).await?;
        run.require(&["running"])?;
        if run.paused || run.rolling_back {
            return Err(Fault::Own(MigrationError::RunState));
        }
        tx.run::<SetPaused>((id, true)).await?;
        let run = view(tx, id).await?;
        once.keep(tx, PauseRunResponse { run }).await
    }

    /// Continues a paused run, or a failed one from its checkpoint.
    pub(crate) async fn go_on(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ResumeRun>,
        request: ResumeRunRequest,
    ) -> Result<ResumeRunResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let id = row_of(request.run_id);
        let run = locked(tx, id).await?;
        run.require(&["running", "failed"])?;
        if run.rolling_back || run.state == "running" && !run.paused {
            return Err(Fault::Own(MigrationError::RunState));
        }
        tx.run::<SetPaused>((id, false)).await?;
        if run.state == "failed" {
            // The index of the running run refuses a second one.
            tx.run::<SetState>((id, "running", None))
                .await
                .map_err(|_| Fault::Own(MigrationError::RunAlreadyActive))?;
        }
        let run = view(tx, id).await?;
        once.keep(tx, ResumeRunResponse { run }).await
    }

    /// Marks a run to be rolled back; the driver does the work, batch by batch.
    pub(crate) async fn rollback(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RollbackRun>,
        request: RollbackRunRequest,
    ) -> Result<RollbackRunResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        let id = row_of(request.run_id);
        let cause = || Cause::operation("migration.RollbackRun");
        let boundary = Boundary::new("migration.Rollback", "store2", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let asked = ctx
            .transaction_boxed(cause(), |tx| {
                let once = once.clone();
                Box::pin(async move {
                    if let Some(first) = once.answer::<RollbackRunResponse>(tx).await? {
                        return Ok::<_, Fault>(Err(first));
                    }
                    let run = locked(tx, id).await?;
                    undoable(&run)?;
                    // A run that others were built upon is not taken from under them.
                    // Nor one with a customer who moved to the new system.
                    if tx.optional::<BuiltUpon>((id,)).await? != Some((false,))
                        || tx.optional::<SwitchedInRun>((id,)).await? != Some((false,))
                    {
                        return Err(NOT_POSSIBLE);
                    }
                    Ok(Ok((run.environment, targets(&created(tx, id).await?))))
                })
            })
            .await?;
        let (environment, all) = match asked {
            Ok(asked) => asked,
            Err(first) => return Ok(first),
        };
        let owners = self.environments.of(&environment);
        let owners = owners.ok_or(Fault::General(GeneralError::FeatureDisabled))?;
        if owners.moved(&all).await.map_err(|_| Fault::down())? {
            return Err(NOT_POSSIBLE);
        }
        let boundary = Boundary::new("migration.Rollback", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(cause(), |tx| {
            let once = once.clone();
            Box::pin(async move {
                if let Some(first) = once.answer(tx).await? {
                    return Ok(first);
                }
                undoable(&locked(tx, id).await?)?;
                tx.run::<SetRolling>((id, true)).await?;
                let run = view(tx, id).await?;
                once.keep(tx, RollbackRunResponse { run }).await
            })
        })
        .await
    }

    /// Does the rollback: what was handed out is finished first, so that it is known; then
    /// balances are reversed, then objects removed, then the run is rolled back.
    pub(crate) async fn undo(
        &self,
        ctx: &mut Context,
        run_id: MigrationRunId,
    ) -> Result<(), Fault> {
        let id = row_of(run_id);
        let cause = || Cause::operation("migration.Rollback");
        let boundary = Boundary::new("migration.Undo", "store5", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let (state, environment) = ctx
            .transaction_boxed(cause(), |tx| {
                Box::pin(async move {
                    let run = locked(tx, id).await?;
                    Ok::<_, Fault>((run.state, run.environment))
                })
            })
            .await?;
        if state != "compared" {
            let replayed = Box::pin(self.execute(ctx, run_id)).await;
            if !matches!(replayed, Ok(crate::Progress::RollingBack)) {
                return Ok(());
            }
        }
        let owners = self.environments.of(&environment);
        let owners = owners.ok_or(Fault::General(GeneralError::FeatureDisabled))?;
        let boundary = Boundary::new("migration.Undo", "store4", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let made = ctx
            .transaction_boxed(cause(), |tx| Box::pin(async move { created(tx, id).await }))
            .await?;
        match owners.close_for_rollback(&targets(&made)).await {
            Ok(()) => {}
            Err(PortError::Unknown) => return Ok(()),
            // A customer moved money meanwhile: nothing is removed and the run goes on.
            Err(PortError::Refused(_)) => {
                let boundary = Boundary::new("migration.Undo", "store3", Moment::BeforeChange);
                self.boundaries.step_boundary(boundary);
                ctx.transaction_boxed(cause(), |tx| {
                    Box::pin(async move {
                        locked(tx, id).await?;
                        tx.run::<SetRolling>((id, false)).await?;
                        Ok::<_, Fault>(())
                    })
                })
                .await?;
                return Err(NOT_POSSIBLE);
            }
        }
        if !self.reverse(ctx, id, &environment, &**owners).await? {
            return Ok(());
        }
        for part in made.chunks(usize::try_from(self.settings.batch().max(1)).unwrap_or(1)) {
            for (_, object_type, key, target) in part {
                let marks = [
                    environment.as_bytes(),
                    object_type.as_bytes(),
                    key.as_bytes(),
                ];
                let key = hex(&self.keys.mark("remove", &marks));
                match owners.remove(object_type, target, &key).await {
                    Ok(()) => {}
                    Err(PortError::Unknown) => return Ok(()),
                    Err(PortError::Refused(_)) => return Err(NOT_POSSIBLE),
                }
            }
            let done = targets(part).join(",");
            let boundary = Boundary::new("migration.Undo", "store2", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            ctx.transaction_boxed(cause(), |tx| {
                let done = &done;
                Box::pin(async move {
                    locked(tx, id).await?;
                    tx.run::<MarkRemoved>((id, done)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        let boundary = Boundary::new("migration.Undo", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(cause(), |tx| {
            Box::pin(async move { close(tx, run_id).await })
        })
        .await
    }

    /// Reverses the opening balances batch by batch; false when an answer is missing.
    async fn reverse(
        &self,
        ctx: &mut Context,
        id: RowId,
        environment: &str,
        owners: &dyn Owners,
    ) -> Result<bool, Fault> {
        let size = i64::from(self.settings.batch().max(1));
        let cause = || Cause::operation("migration.Rollback");
        loop {
            let boundary = Boundary::new("migration.Reverse", "store2", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            let rows = ctx
                .transaction_boxed(cause(), |tx| {
                    Box::pin(async move { Ok::<_, Fault>(tx.all::<ToReverse>((id, size)).await?) })
                })
                .await?;
            if rows.is_empty() {
                return Ok(true);
            }
            let mut batch = Vec::new();
            for (wallet, currency, amount, held) in &rows {
                if *amount == 0 {
                    continue;
                }
                let currency = Currency::parse(currency).map_err(|_| DAMAGED)?;
                let marks = [environment.as_bytes(), wallet.as_bytes()];
                batch.push(Opening {
                    key: hex(&self.keys.mark("reversal", &marks)),
                    wallet: wallet.clone(),
                    balance: Money::new(currency, *amount),
                    held: Money::new(currency, *held),
                });
            }
            if !batch.is_empty() {
                let results = owners.reverse_openings(&batch).await;
                let Some(results) = results.ok().filter(|r| r.len() == batch.len()) else {
                    return Ok(false);
                };
                if results.iter().any(Result::is_err) {
                    return Err(NOT_POSSIBLE);
                }
            }
            let wallets: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
            let wallets = wallets.join(",");
            let boundary = Boundary::new("migration.Reverse", "store", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            ctx.transaction_boxed(cause(), |tx| {
                let wallets = &wallets;
                Box::pin(async move {
                    locked(tx, id).await?;
                    tx.run::<MarkReversed>((id, wallets)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
    }
}

/// The run is rolled back: once, with its event.
async fn close(tx: &mut Tx<'_>, run_id: MigrationRunId) -> Result<(), Fault> {
    let id = row_of(run_id);
    let run = locked(tx, id).await?;
    if run.state == "rolled_back" {
        return Ok(());
    }
    tx.run::<RemoveRest>((id,)).await?;
    tx.run::<SetState>((id, "rolled_back", None)).await?;
    tx.run::<WithdrawItems>((id,)).await?;
    let shown = view(tx, id).await?;
    let event = MigrationRunFinished {
        run_id,
        r#use: shown.r#use,
        state: shown.state,
        counts: shown.counts,
    };
    tell(tx, &run, run_id, MigrationEvent::RunFinished(event)).await
}
