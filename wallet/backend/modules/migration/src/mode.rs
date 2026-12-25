// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The change of `wallet.mode` (MIG-080): money stands still, the balances of every wallet are
//! read on both sides, and only the same money changes the provider.

use kit_db::{Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{MigrationRunId, StaffId};
use serde_json::{Value, json};

use crate::common::{locked, row_of, uuid_text};
use crate::departure::Side;
use crate::fault::{DAMAGED, Fault, refusal};
use crate::module::MigrationModule;
use crate::ports::PortError;
use crate::queries::{AddAfter, AddBefore, BeginMode, ModeAgrees, ModeRun, ModeState, SetMode};
use crate::{MigrationError, Refusal};

const CAUSE: &str = "migration.ChangeMode";
const DIFFERS: Fault = Fault::Own(MigrationError::ModeChangeDiffers);

impl MigrationModule {
    /// Changes the mode for a run of use `mode_change`, decided by two persons who did not
    /// prepare it. A repeat goes on where the last call stopped.
    ///
    /// # Errors
    ///
    /// `WLT-2612` while money is open or any wallet differs, `WLT-2600` for a run that is no
    /// change of mode, or an error of the database or a part.
    pub async fn change_mode(
        &self,
        ctx: &mut Context,
        run: MigrationRunId,
        first: StaffId,
        second: StaffId,
    ) -> Result<(), Refusal<MigrationError>> {
        let pair = (first.to_string(), second.to_string());
        self.changing(ctx, row_of(run), pair).await.map_err(refusal)
    }

    async fn changing(
        &self,
        ctx: &mut Context,
        run: RowId,
        pair: (String, String),
    ) -> Result<(), Fault> {
        let mark = self.keys.mark("mode", &[&self.random_bytes()]);
        let fresh = RowId::new(*mark.first_chunk::<16>().ok_or(DAMAGED)?);
        let (state, attempt, previous) = self.open_change(ctx, run, fresh, pair).await?;
        let port = &self.ports.departure;
        // Each attempt holds money still on its own, so that one never frees another's.
        let holder = uuid_text(attempt)?;
        let holder = holder.as_str();
        let thaw = || async { port.thaw(holder).await.map_err(|_| Fault::down()) };
        if state == "in_effect" {
            return thaw().await;
        }
        port.freeze(holder).await.map_err(|_| Fault::down())?;
        if let Some(previous) = previous {
            let previous = uuid_text(previous)?;
            let freed = port.thaw(previous.as_str()).await;
            freed.map_err(|_| Fault::down())?;
        }
        if state == "comparing"
            && let Err(fault) = self.compare_sides(ctx, run, attempt).await
        {
            thaw().await?;
            return Err(fault);
        }
        match port.take_effect().await {
            Ok(()) => {}
            // Not known whether it holds: money stands still until a repeat tells.
            Err(PortError::Unknown) => return Err(Fault::down()),
            Err(PortError::Refused(_)) => {
                self.set_mode(ctx, run, attempt, "comparing").await?;
                thaw().await?;
                return Err(Fault::down());
            }
        }
        self.set_mode(ctx, run, attempt, "in_effect").await?;
        thaw().await
    }

    fn random_bytes(&self) -> [u8; 16] {
        row_of(MigrationRunId::new(&*self.clock, &*self.random))
            .as_bytes()
            .to_owned()
    }

    async fn open_change(
        &self,
        ctx: &mut Context,
        run: RowId,
        fresh: RowId,
        pair: (String, String),
    ) -> Result<(String, RowId, Option<RowId>), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "migration.mode",
            "open_change",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(CAUSE), |tx| {
            let (first, second) = (&pair.0, &pair.1);
            Box::pin(async move {
                locked(tx, run).await?;
                let row = tx.optional::<ModeRun>((run,)).await?;
                let (used, environment, state, prepared) = row.ok_or(DAMAGED)?;
                if (&*used, &*environment, &*state) != ("mode_change", "live", "prepared") {
                    return Err(Fault::Own(MigrationError::RunState));
                }
                if first == second || *first == prepared || *second == prepared {
                    return Err(Fault::General(GeneralError::NotAllowed));
                }
                let found = tx.optional::<ModeState>((run,)).await?;
                if let Some((state, attempt)) = &found
                    && state != "comparing"
                {
                    return Ok((state.clone(), *attempt, None));
                }
                if tx.run::<BeginMode>((run, fresh, first, second)).await? != 1 {
                    return Err(Fault::Own(MigrationError::RunState));
                }
                Ok::<_, Fault>(("comparing".to_owned(), fresh, found.map(|row| row.1)))
            })
        })
        .await
    }

    async fn set_mode(
        &self,
        ctx: &mut Context,
        run: RowId,
        attempt: RowId,
        state: &'static str,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "migration.mode",
            "set_mode",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(CAUSE), |tx| {
            Box::pin(async move {
                locked(tx, run).await?;
                if tx.run::<SetMode>((run, attempt, state)).await? != 1 {
                    return Err(Fault::Own(MigrationError::RunState));
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Reads both sides while nothing moves; `agreed` only if all is the same.
    async fn compare_sides(
        &self,
        ctx: &mut Context,
        run: RowId,
        attempt: RowId,
    ) -> Result<(), Fault> {
        match self.ports.departure.open_money().await {
            Ok(false) => {}
            Ok(true) => return Err(DIFFERS),
            Err(_) => return Err(Fault::down()),
        }
        for side in [Side::Before, Side::After] {
            self.read_side(ctx, run, attempt, side).await?;
        }
        self.boundaries.step_boundary(Boundary::new(
            "migration.mode",
            "compare_sides",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(CAUSE), |tx| {
            Box::pin(async move {
                locked(tx, run).await?;
                if tx.optional::<ModeAgrees>((run, attempt)).await? != Some((true,)) {
                    return Err(DIFFERS);
                }
                // Another call may have taken over: then this one changes nothing.
                if tx.run::<SetMode>((run, attempt, "agreed")).await? != 1 {
                    return Err(Fault::Own(MigrationError::RunState));
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn read_side(
        &self,
        ctx: &mut Context,
        run: RowId,
        attempt: RowId,
        side: Side,
    ) -> Result<(), Fault> {
        let mut after = String::new();
        loop {
            let page = self.ports.departure.balances(side, &after).await;
            let page = page.map_err(|_| Fault::down())?;
            if page.is_empty() {
                return Ok(());
            }
            let mut rows = Vec::new();
            for wallet in &page {
                // A page that does not go on would never end or count a wallet twice.
                if wallet.wallet <= after || wallet.balances.is_empty() {
                    return Err(DAMAGED);
                }
                after.clone_from(&wallet.wallet);
                rows.extend(wallet.balances.iter().map(|m| {
                    json!({"wallet": wallet.wallet, "currency": m.currency().code(),
                        "minor": m.minor_units()})
                }));
            }
            let rows = Value::from(rows).to_string();
            self.boundaries.step_boundary(Boundary::new(
                "migration.mode",
                "read_side",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation(CAUSE), |tx| {
                let rows = &rows;
                Box::pin(async move {
                    match side {
                        Side::Before => tx.run::<AddBefore>((run, attempt, rows)).await?,
                        Side::After => tx.run::<AddAfter>((run, attempt, rows)).await?,
                    };
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
    }
}
