// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `movement` tells and asks about a payment (`MKT-043`, `MKT-045`). This module moves no
//! money.

use kit_db::{Cause, Context, DbError};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, PartyId, PaymentRequestId};
use kit_money::Money;

use crate::payments::{finished, lock};
use crate::queries::{
    FinishCharge, FinishRefund, FinishRequest, FinishTake, SettleDiscount, SubmitRequest,
};
use crate::{Fault, MarketError, MarketModule, MarketPaymentState};

/// A movement that `movement` is about to submit for a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Submission {
    /// The request.
    pub request: PaymentRequestId,
    /// The quote that the customer approved.
    pub quote: kit_ids::QuoteId,
    /// The movement.
    pub movement: MovementId,
    /// Who pays.
    pub payer: PartyId,
    /// What is paid.
    pub amount: Money,
}

impl MarketModule {
    /// Takes the movement that `movement` is about to submit (`MKT-043`): of all approvals of
    /// one request exactly one passes, only with the content that was shown, and only while
    /// partner and mini app serve. A repeat of the same movement passes again.
    ///
    /// # Errors
    /// `WLT-2209`, and those of the database.
    pub async fn movement_submitted(
        &self,
        ctx: &mut Context,
        paid: &Submission,
    ) -> Result<(), Fault> {
        let (id, movement) = (paid.request.to_string(), paid.movement.to_string());
        let (quote, payer) = (paid.quote.to_string(), paid.payer.to_string());
        self.boundaries.step_boundary(Boundary::new(
            "market.movementSubmitted",
            "take",
            Moment::BeforeChange,
        ));
        let done = ctx
            .transaction_boxed(Cause::event("market.movementSubmitted"), |tx| {
                let (id, movement, quote, payer) = (&id, &movement, &quote, &payer);
                Box::pin(async move {
                    let found = lock(tx, Some(id), None).await?.ok_or(Fault::not_found())?;
                    let same = found.quote.as_ref() == Some(quote)
                        && found.party.as_ref() == Some(payer)
                        && found.total() == paid.amount;
                    if same && found.movement.as_ref() == Some(movement) {
                        return Ok(());
                    }
                    if !same || found.state != "reviewing" || !found.quoted || !found.payable {
                        return Err(MarketError::RequestNotPayable.into());
                    }
                    tx.run::<SubmitRequest>((id, movement)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await;
        match done {
            // A rule of the database: a stop, a limit, or the same movement for another one.
            Err(Fault::Database(DbError::NotAllowed | DbError::Refused { .. })) => {
                Err(MarketError::RequestNotPayable.into())
            }
            done => done,
        }
    }

    /// Takes the final state of a movement of a payment, refund, charge, benefit or redemption
    /// (`MKT-045`). Only this
    /// makes a request `paid`. A repeat and an unknown movement change nothing.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn movement_finished(
        &self,
        ctx: &mut Context,
        movement: MovementId,
        completed: bool,
        fee: Money,
    ) -> Result<(), Fault> {
        if fee.minor_units() < 0 {
            return Err(Fault::General(GeneralError::InvalidRequest {
                field: "fee",
            }));
        }
        let text = movement.to_string();
        // For a discount of the institution, which is owed to the shop.
        let reward = MovementId::new(&*self.clock, &*self.random).to_string();
        self.boundaries.step_boundary(Boundary::new(
            "market.movementFinished",
            "finish",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::event("market.movementFinished"), |tx| {
            let (text, reward) = (&text, &reward);
            Box::pin(async move {
                let found = lock(tx, None, Some(text)).await?;
                if let Some(found) = found.filter(|row| row.state == "processing") {
                    let (word, state) = if completed {
                        ("paid", MarketPaymentState::Paid)
                    } else {
                        ("not_paid", MarketPaymentState::NotPaid)
                    };
                    if fee.currency() != found.amount.currency() {
                        return Err(Fault::invalid("fee"));
                    }
                    let kept = if completed { fee.minor_units() } else { 0 };
                    tx.run::<FinishRequest>((&found.id, word, kept)).await?;
                    tx.optional::<SettleDiscount>((&found.id, reward)).await?;
                    finished(tx, &found.id, &found.partner, Some(movement), state).await?;
                }
                let currency = Some(fee.currency().code());
                let values = (&**text, completed, fee.minor_units(), currency);
                tx.optional::<FinishRefund>(values).await?;
                tx.optional::<FinishCharge>(values).await?;
                self.finish_reward(tx, text, completed).await?;
                self.finish_redemption(tx, text, completed).await?;
                tx.optional::<FinishTake>((text, completed)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        self.send_notices(ctx).await?;
        Ok(())
    }
}
