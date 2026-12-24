// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What every program of the module does by itself, again and again: it drops the keys of
//! erased parties and wraps keys anew after a change of the key of the institution. Also the
//! right to act, which no party has without a relation.

use core::time::Duration;

use kit_db::{Cause, Context};
use kit_jobs::{Step, Stopping, repeat_until};

use crate::module::{party_of, row};
use crate::queries::{ErasedAmong, StateOf, Survivor};
use crate::{CheckRightRequest, CheckRightResponse, Fault, Parties, PartyError};

/// The pause between two rounds that found nothing. A replica keeps an opened key of an
/// erased party no longer than this.
const PAUSE: Duration = Duration::from_secs(1);
/// Parties whose keys one transaction wraps anew.
const BATCH: u16 = 100;

impl Parties {
    /// Drops the opened keys of parties that were erased, also by another replica. Every
    /// replica runs it; there is no message that reaches all of them.
    ///
    /// # Errors
    /// A fault of the database.
    pub async fn drop_erased_keys(&self, ctx: &mut Context) -> Result<usize, Fault> {
        let cached = self.sealer.cached();
        if cached.is_empty() {
            return Ok(0);
        }
        let ids: Vec<_> = cached.into_iter().map(row).collect();
        let ids = &ids;
        let erased = ctx
            .transaction_boxed(Cause::job("party.DropKeys"), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.all::<ErasedAmong>((ids,)).await?) })
            })
            .await?;
        let count = erased.len();
        for (id,) in erased {
            self.forget_keys(party_of(id)?);
        }
        Ok(count)
    }

    /// One round of the work of the module. Every step is its own transaction and may be done
    /// again after a crash.
    ///
    /// # Errors
    /// A fault of the database or of the key service.
    pub async fn upkeep(&self, ctx: &mut Context) -> Result<Step, Fault> {
        self.drop_erased_keys(ctx).await?;
        let wrapped = ctx
            .transaction_boxed(Cause::job("party.RewrapKeys"), |tx| {
                Box::pin(async move { self.rewrap_keys(tx, BATCH).await })
            })
            .await?;
        let moved = self.advance_phones(ctx).await?;
        Ok(if moved || wrapped == usize::from(BATCH) {
            Step::Busy
        } else {
            Step::Idle
        })
    }

    /// Repeats [`Parties::upkeep`] until the program is to end.
    pub async fn maintain<C, T>(&self, stopping: Stopping, context: C, trouble: T)
    where
        C: Fn() -> Context + Send,
        T: Fn(&Fault) + Clone + Send,
    {
        repeat_until(stopping, PAUSE, || {
            let (parties, trouble, mut ctx) = (self.clone(), trouble.clone(), context());
            async move {
                parties.upkeep(&mut ctx).await.unwrap_or_else(|fault| {
                    trouble(&fault);
                    Step::Idle
                })
            }
        })
        .await;
    }

    /// Whether a party may act for another. A blocked party has no right (PTY-007), and
    /// nobody has one without an active relation.
    ///
    /// # Errors
    /// `WLT-1300` for an unknown party, else `WLT-1318`.
    pub(crate) async fn check_right_in(
        &self,
        ctx: &mut Context,
        request: &CheckRightRequest,
    ) -> Result<CheckRightResponse, Fault> {
        let id = row(request.party_id);
        ctx.transaction_boxed(Cause::operation("party.CheckRight"), |tx| {
            Box::pin(async move {
                let id = tx.optional::<Survivor>((id,)).await?.map_or(id, |(id,)| id);
                match tx.optional::<StateOf>((id,)).await? {
                    None => Err(PartyError::PartyNotFound.into()),
                    Some(_) => Err(PartyError::NoRightToAct.into()),
                }
            })
        })
        .await
    }
}
