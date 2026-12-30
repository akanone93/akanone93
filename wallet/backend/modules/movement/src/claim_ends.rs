// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How waiting money ends without its claimant, by the end of its lifetime or a cancellation,
//! and what is done after a claim: the confirmation of the sender's limits.

use kit_contract::EntityRef;
use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::MovementId;
use kit_money::Money;
use ledger::LedgerSide;

use crate::booking::Act;
use crate::definitions::Definition;
use crate::engine::{Fault, row};
use crate::events_out::publish_ended;
use crate::journal::{definition_of, lines};
use crate::process::step;
use crate::queries::{ClaimsDue, ClaimsUnsettled, LockMovement, SettledClaim};
use crate::stored::{Stored, load};
use crate::taxes::Taxes;
use crate::{Engine, MovementState};

impl Engine {
    /// Confirms the sender's limits of a claimed movement, once.
    pub(crate) async fn settle_claim(
        &self,
        ctx: &mut Context,
        id: MovementId,
    ) -> Result<(), Fault> {
        let pricing = &self.parts.pricing;
        self.boundaries.step_boundary(Boundary::new(
            "movement.Resume",
            "settle_claim",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("movement.Resume"), |tx| {
            Box::pin(async move {
                pricing.confirm_limits(tx, id).await?;
                tx.optional::<SettledClaim>((row(id.to_bytes()),)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Every claim whose sender's limits are still only reserved.
    async fn settle_claims(&self, ctx: &mut Context, page: u16) -> Result<(), Fault> {
        let (mut after, mut first) = (row([0; 16]), None);
        loop {
            let asked = (after, i64::from(page.max(1)));
            let open = ctx
                .read_boxed(|rx| Box::pin(rx.all::<ClaimsUnsettled>(asked)))
                .await?;
            let Some(&(last,)) = open.last() else {
                break;
            };
            after = last;
            for (id,) in open {
                let id = MovementId::from_bytes(*id.as_bytes());
                let settled = match id {
                    Ok(id) => self.settle_claim(ctx, id).await,
                    Err(_) => Err(Fault::Damaged("movement")),
                };
                first = first.or(settled.err());
            }
        }
        first.map_or(Ok(()), Err)
    }

    /// Mirrors the reservation of money that nobody has claimed: `cancelled` by this person,
    /// or `expired`. The charges come back as the fee rule of the quote says.
    pub(crate) async fn close_claim(
        &self,
        ctx: &mut Context,
        stored: &Stored,
        by: Option<EntityRef>,
    ) -> Result<(), Fault> {
        let claim = stored.claim.ok_or(Fault::Damaged("claim"))?;
        let known = definition_of(stored)?;
        let reserved = Definition {
            postings: known.reserve,
            ..*known
        };
        let mut back = stored.clone();
        if !claim.give_back {
            let zero = Money::new(stored.fee.currency(), 0);
            back.fee = zero;
            back.tax = zero;
            back.taxes = Taxes::new();
            back.movement.total = Some(back.movement.amount);
        }
        let mut mirrored = lines(&reserved, &back, None)?;
        for line in &mut mirrored {
            line.side = match line.side {
                LedgerSide::Debit => LedgerSide::Credit,
                LedgerSide::Credit => LedgerSide::Debit,
            };
        }
        let request = self.claim_post(stored, mirrored)?;
        self.book_claim(ctx, stored, request, Act::Unclaimed(by))
            .await
    }

    /// The first part of the mirror. False if the money does not wait any more.
    pub(crate) async fn unclaimed(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        cancelled: bool,
    ) -> Result<bool, Fault> {
        use MovementState::{AwaitingApproval, Cancelled, Expired};
        let ids = [row(id.to_bytes())];
        let states = tx.lock::<LockMovement>(&ids).await?;
        let state = states.into_iter().find_map(|(state,)| state);
        if state.as_deref() != Some(AwaitingApproval.code()) {
            return Ok(false);
        }
        let stored = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        let until = stored.claim.ok_or(Fault::Damaged("claim"))?.until_ms;
        let now = self.now();
        if !cancelled && now < until {
            return Ok(false);
        }
        self.point()?;
        let to = if cancelled { Cancelled } else { Expired };
        step(tx, id, (AwaitingApproval, to), None, now).await?;
        self.point()?;
        self.parts.pricing.release_limits(tx, id).await?;
        self.point()?;
        Ok(true)
    }

    /// The last part of the mirror: the event.
    pub(crate) async fn gave_up(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        by: Option<EntityRef>,
    ) -> Result<(), Fault> {
        let done = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        publish_ended(tx, &done, by).await?;
        self.point()
    }

    /// Ends every claim whose lifetime has passed, `page` at a time.
    pub(crate) async fn end_claims(&self, ctx: &mut Context, page: u16) -> Result<(), Fault> {
        let settled = self.settle_claims(ctx, page).await;
        let (mut after, mut last, mut first) = (i64::MIN, row([0; 16]), settled.err());
        loop {
            let asked = (self.now(), i64::from(page.max(1)), after, last);
            let due = ctx
                .read_boxed(|rx| Box::pin(rx.all::<ClaimsDue>(asked)))
                .await?;
            let Some(&(id, until)) = due.last() else {
                break;
            };
            (after, last) = (until, id);
            for (id, _) in due {
                first = first.or(self.end_claim(ctx, id).await.err());
            }
        }
        first.map_or(Ok(()), Err)
    }

    async fn end_claim(&self, ctx: &mut Context, id: RowId) -> Result<(), Fault> {
        let id = MovementId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("movement"))?;
        let stored = self.read_claim(ctx, id).await?;
        self.whole(ctx, id).await?;
        match self.close_claim(ctx, &stored, None).await {
            // A claim or a cancellation has won.
            Err(fault) => {
                let now = self.read_claim(ctx, id).await?.movement.state;
                if now == MovementState::AwaitingApproval {
                    Err(fault)
                } else {
                    Ok(())
                }
            }
            Ok(()) => Ok(()),
        }
    }
}
