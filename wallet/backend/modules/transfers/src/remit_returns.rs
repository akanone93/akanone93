// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The credit of a returned transfer abroad (`TRF-035`): `movement` books it with its type
//! `return`, this module asks for it and keeps that it was made. Asking again is harmless, so
//! a stop or a silent part loses nothing.

use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::MovementId;
use kit_money::{Currency, Money};

use crate::fault::Fault;
use crate::queries::{AddRemitReturn, RemitReturnDue, RemitReturnsOpen};
use crate::{Outside, ReturnCredit, TransferModule, TransferRefusal};

impl<O: Outside> TransferModule<O> {
    /// Asks `movement` for the credit of one returned transfer, where none is stored.
    pub(crate) async fn credit_return_of(
        &self,
        ctx: &mut Context,
        movement: &str,
    ) -> Result<(), Fault> {
        let due = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<RemitReturnDue>((movement,))))
            .await?;
        let Some((party, sent, sent_in, received, received_in, at_original_rate)) = due else {
            return Ok(());
        };
        let money = |minor, currency: &str| {
            let currency = Currency::parse(currency).map_err(|_| Fault::Damaged("currency"))?;
            Ok::<_, Fault>(Money::new(currency, minor))
        };
        let ask = ReturnCredit {
            original: movement.to_owned(),
            party,
            sent: money(sent, &sent_in)?,
            received: money(received, &received_in)?,
            at_original_rate,
        };
        // Silent or not able yet: nothing is stored and the job asks again.
        let Ok(Some(credited)) = self.outside.credit_return(&ask).await else {
            return Ok(());
        };
        let amount = credited.amount;
        let fits = credited.original == ask.original
            && credited.party == ask.party
            && credited.movement_id != ask.original
            && MovementId::parse(&credited.movement_id).is_ok()
            && amount.currency() == ask.sent.currency()
            && amount.minor_units() > 0
            && (!ask.at_original_rate || amount == ask.sent);
        if !fits {
            return Err(Fault::Damaged("return"));
        }
        let (booked, minor) = (credited.movement_id.as_str(), amount.minor_units());
        let currency = amount.currency().code();
        self.boundaries.step_boundary(Boundary::new(
            "transfer.ReturnCredited",
            "credit_return_of",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("transfer.ReturnCredited"), |tx| {
            Box::pin(async move {
                tx.run::<AddRemitReturn>((movement, booked, minor, currency))
                    .await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// The job for the credits that are still missing: up to `page` transfers after `after`,
    /// which is empty at the start. Returns the last one seen; nothing at the end.
    ///
    /// # Errors
    /// The database did not do the work, or `movement` answered with another credit.
    pub async fn credit_returns(
        &self,
        ctx: &mut Context,
        after: &str,
        page: u16,
    ) -> Result<Option<String>, TransferRefusal> {
        let page = i64::from(page);
        let open = ctx
            .read_boxed(|rx| Box::pin(rx.all::<RemitReturnsOpen>((after, page))))
            .await
            .map_err(Fault::from)?;
        for (movement,) in &open {
            self.credit_return_of(ctx, movement).await?;
        }
        Ok(open.into_iter().next_back().map(|(movement,)| movement))
    }
}
