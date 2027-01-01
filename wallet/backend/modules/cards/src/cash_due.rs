// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What happens to orders of cash without a request: their end, the enquiry where a machine has
//! not reported, and the word to `movement`, until it is taken (`CRD-084`, `CRD-085`).

use kit_db::Context;
use kit_money::Money;

use crate::cash::{CashRow, lock_order, save_order, tell_ended};
use crate::module::{CardModule, transaction};
use crate::ports::{CashHold, Said};
use crate::queries::{CashQuestionOf, DueCash};
use crate::store::Fault;

/// When a step that was not taken is tried again.
const AGAIN: i64 = 60_000;

impl CardModule {
    pub(crate) async fn work_cash(&self, ctx: &mut Context) -> Result<(), Fault> {
        let now = self.now_ms();
        let found = transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            Box::pin(async move { Ok(tx.all::<DueCash>((now,)).await?) })
        })
        .await?;
        let mut first = None;
        for (id,) in found {
            // One order that cannot go on holds up no other.
            first = first.or(self.one_cash(ctx, &id, now).await.err());
        }
        first.map_or(Ok(()), Err)
    }

    async fn one_cash(&self, ctx: &mut Context, id: &str, now: i64) -> Result<(), Fault> {
        let of = id.to_owned();
        let row = transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let id = of.clone();
            Box::pin(async move {
                let mut row = lock_order(tx, &id).await?;
                if ["quoted", "ready"].contains(&row.state.as_str()) && row.ends_ms <= now {
                    row.end("expired", now);
                    tell_ended(tx, &row, "expired").await?;
                }
                if row.money == "done" || row.next_ms > now {
                    return Ok(None);
                }
                // Taken by this run; what is not done is due again after a while.
                row.next_ms = now.saturating_add(AGAIN);
                save_order(tx, &row).await?;
                Ok(Some(row))
            })
        })
        .await?;
        match row {
            Some(row) if row.money == "due" => self.settle_cash(ctx, &row).await,
            Some(row) if row.state == "asked" => self.enquire_cash(ctx, &row, now).await,
            _ => Ok(()),
        }
    }

    /// Tells `movement` how the order has ended. Only its answer ends the work.
    async fn settle_cash(&self, ctx: &mut Context, row: &CashRow) -> Result<(), Fault> {
        let movement = match &row.movement_id {
            Some(movement) => movement.clone(),
            // Nobody has seen a code, but the quote may have been confirmed.
            None => match self.parts.cash.cash_hold(&row.quote_id).await {
                Some(CashHold::Held(movement)) => movement,
                Some(CashHold::Over) => return self.settled(ctx, &row.id).await,
                Some(CashHold::Waiting) | None => return Ok(()),
            },
        };
        let whole = row.amount()?;
        let given = row.given_minor;
        let given = given.map(|minor| Money::new(whole.currency(), minor));
        if self.parts.cash.report_cash(&movement, whole, given).await {
            self.settled(ctx, &row.id).await?;
        }
        Ok(())
    }

    async fn settled(&self, ctx: &mut Context, id: &str) -> Result<(), Fault> {
        let id = id.to_owned();
        transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let id = id.clone();
            Box::pin(async move {
                let mut row = lock_order(tx, &id).await?;
                "done".clone_into(&mut row.money);
                save_order(tx, &row).await
            })
        })
        .await
    }

    /// Asks the processor what the machine did. The reservation stays until somebody knows.
    async fn enquire_cash(&self, ctx: &mut Context, row: &CashRow, now: i64) -> Result<(), Fault> {
        let id = row.id.clone();
        let asked = transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let id = id.clone();
            Box::pin(async move { Ok(tx.optional::<CashQuestionOf>((&id,)).await?) })
        })
        .await?;
        let (_, reference) = asked.ok_or(Fault::Damaged("question"))?;
        let Said::Done(given) = self.parts.processor.cash_outcome(&reference).await else {
            if row.ends_ms <= now {
                self.parts.alerts.raise("card.cashUnclear", "");
            }
            return Ok(());
        };
        let (module, id) = (self.clone(), row.id.clone());
        transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let (module, id) = (module.clone(), id.clone());
            Box::pin(async move { module.cash_told(tx, &id, given).await })
        })
        .await
    }
}
