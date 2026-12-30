// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money received whose program stopped before the booking (MOV-031, MOV-061). A network that
//! reports a payment once is not asked to report it again: the statement was proven when the
//! reference was stored, so the job goes on from what is stored, and asks everything again
//! that may have changed since.

use kit_db::{Cause, Context, Digest, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, WalletId};

use pricing_limits::PricingFault;

use crate::engine::{Engine, Fault, row};
use crate::queries::{Arriving, HashOf};
use crate::receiving::{Arrival, Next};
use crate::sending::JOB;
use crate::stored::{Stored, load};

type Waits = (RowId, i64, String, String, Digest);

impl Engine {
    /// Books what was decided at or before `before_ms` and is not booked, the oldest first. One
    /// that fails does not stop those behind it and stays for the next run.
    pub(crate) async fn carry_arrivals(
        &self,
        ctx: &mut Context,
        before_ms: i64,
        page: u16,
    ) -> Result<(), Fault> {
        if self.arrivals.is_none() {
            return Ok(());
        }
        let (mut after, mut last, mut first) = (i64::MIN, row([0; 16]), None);
        loop {
            let asked = (before_ms, i64::from(page.max(1)), after, last);
            let waits = ctx
                .read_boxed(|rx| Box::pin(rx.all::<Arriving>(asked)))
                .await?;
            let Some(&(id, created, ..)) = waits.last() else {
                break;
            };
            (after, last) = (created, id);
            for one in waits {
                first = first.or(self.carry_arrival(ctx, one).await.err());
            }
        }
        first.map_or(Ok(()), Err)
    }

    /// Frees what an earlier decision to credit has reserved of the limits, if there was one.
    pub(crate) async fn unreserve(&self, tx: &mut Tx<'_>, id: MovementId) -> Result<(), Fault> {
        match self.parts.pricing.release_limits(tx, id).await {
            Ok(()) | Err(PricingFault::NotFound) => Ok(()),
            Err(fault) => Err(fault.into()),
        }
    }

    async fn carry_arrival(&self, ctx: &mut Context, waits: Waits) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(Boundary::new(JOB, "arrive", Moment::BeforeChange));
        let next = ctx
            .transaction_boxed(Cause::job(JOB), |tx| {
                Box::pin(self.arrive_again(tx, waits.clone()))
            })
            .await?;
        if let Next::Book(stored, decision) = next {
            self.book_arrival(ctx, &stored, decision).await?;
        }
        Ok(())
    }

    async fn arrive_again(&self, tx: &mut Tx<'_>, waits: Waits) -> Result<Next, Fault> {
        let (id, _, connector, network_ref, receiver) = waits;
        let id = MovementId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("movement"))?;
        let stored = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        let to = self.number_of(tx, &stored, receiver).await?;
        let arrival = Arrival {
            connector,
            network_ref,
            movement_type: stored.movement.movement_type.as_str().to_owned(),
            amount: stored.movement.amount,
            // Without it the receiver counts as unknown.
            to: to.unwrap_or_default(),
            // What the statement said of it is not kept, so nothing is sent back.
            may_reject: false,
            original_ref: None,
        };
        self.settle_arrival(tx, id, &arrival).await
    }

    /// The number of the wallet of the receiver, if it is still the one that was reported.
    async fn number_of(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        reported: Digest,
    ) -> Result<Option<String>, Fault> {
        let wallet = WalletId::from_bytes(*stored.destination.as_bytes())
            .map_err(|_| Fault::Damaged("wallet"))?;
        let facts = self.parts.directory.wallet(tx, wallet).await?;
        let Some(number) = facts.map(|facts| facts.number) else {
            return Ok(None);
        };
        let now = tx.all::<HashOf>((number.as_str(),)).await?.pop();
        Ok(now.is_some_and(|(now,)| now == reported).then_some(number))
    }
}
