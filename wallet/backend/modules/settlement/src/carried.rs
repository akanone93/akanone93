// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `failed` to `carried` (settlement.md 3.1): the last attempt has certainly failed and its
//! account cannot be used, so the hold ends and the amount goes into the next batch. A payout
//! to the wallet has nobody who could name another one, so it is carried at once.

use kit_db::Context;
use kit_flow::{Boundary, Moment};

use crate::SettlementBatchState as State;
use crate::fault::{Fault, down, not_found};
use crate::module::{SettlementModule, Stored, cause, rows, stored};
use crate::ports::{Outside, Payment};
use crate::queries::{Accounts, CarryFailed, LastPayout, LockCounterparty};

impl<O: Outside> SettlementModule<O> {
    /// Carries a failed batch if that is certain to pay nothing twice. Anything unknown, and a
    /// suspended counterparty, leave the batch and its hold as they are.
    pub(crate) async fn carry_failed(
        &self,
        ctx: &mut Context,
        id: &str,
        found: &Stored,
    ) -> Result<(), Fault> {
        let last = rows!(ctx, LastPayout, (id,))?.pop();
        let (attempt, _, pay_to, destination, _, movement) =
            last.ok_or(Fault::Damaged("payout"))?;
        // Asked again: `movement` must still say that nothing has moved under this key.
        match self.outside.payment(&format!("{id}.{attempt}")).await {
            Payment::NotSent => {}
            Payment::Failed {
                movement_id: said, ..
            } if said.is_none() || movement.is_none() || said == movement => {}
            _ => return Ok(()),
        }
        if pay_to == "account" && self.usable(ctx, found, &destination).await? {
            return Ok(());
        }
        let batch = &found.batch;
        let counterparty = batch.counterparty.as_str();
        let money = batch.currency.code();
        self.stops.point()?;
        let boundary = Boundary::new("settlement.CarryFailed", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(cause("settlement.CarryFailed"), |tx| {
            Box::pin(async move {
                let party = tx
                    .optional::<LockCounterparty>((counterparty, money))
                    .await?;
                if party.ok_or_else(not_found)?.3 {
                    return Ok::<_, Fault>(());
                }
                let now = stored(tx, id).await?.ok_or_else(not_found)?;
                if now.batch.state != State::Failed || tx.run::<CarryFailed>((id,)).await? != 1 {
                    return Ok(());
                }
                self.stops.point()?;
                self.release(tx, id, &now.batch).await?;
                self.stops.point()
            })
        })
        .await?;
        self.stops.point()
    }

    /// Whether the account of the last attempt can still be paid to: it is ours, neither ended
    /// nor returned, and the register holds it for this owner. A new one that waits counts.
    async fn usable(
        &self,
        ctx: &mut Context,
        found: &Stored,
        destination: &str,
    ) -> Result<bool, Fault> {
        let counterparty = found.batch.counterparty.as_str();
        let party = found
            .batch
            .party_id
            .map_or_else(String::new, |p| p.to_string());
        let accounts = rows!(ctx, Accounts, (counterparty,))?;
        if !accounts.iter().any(|row| row.0 == destination) {
            return Ok(false);
        }
        let entry = self.outside.destination(destination).await;
        let Some(entry) = entry.map_err(|_| down())? else {
            return Ok(false);
        };
        // An answer about somebody else or something else is no answer.
        if entry.destination_id != destination
            || entry.counterparty != counterparty
            || entry.party_id != party
        {
            return Err(down());
        }
        Ok(!entry.ended)
    }
}
