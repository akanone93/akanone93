// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Refunds (`MKT-046`). The amount is held in the database before the engine is asked, so that
//! all refunds together never pass what was paid. Where the engine's answer is not known, the
//! amount stays held and the repeat with the same key sends the same movement.

use kit_contract::Admitted;
use kit_db::{Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, PartyId};

use crate::module::read_answer;
use crate::queries::{FinishRefund, RefundingPartner, ReserveRefund};
use crate::server::Calling;
use crate::{
    Fault, MarketError, MarketModule, RefundAsk, RefundPaymentRequest, RefundPaymentResponse, Sent,
    op,
};

/// What the database holds for a refund.
struct Held {
    movement: String,
    payment: String,
    party: String,
}

impl MarketModule {
    pub(crate) async fn refund(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RefundPayment>,
        request: &RefundPaymentRequest,
    ) -> Result<RefundPaymentResponse, Fault> {
        // A suspended partner may still give money back, and an ended one for a time.
        let calling = self.refunding(ctx, admitted, request).await?;
        let partner = calling.id()?;
        let (held, done) = self.reserve(ctx, admitted, request, &calling.id).await?;
        let answer = serde_json::json!({ "movementId": held.movement });
        let answer: RefundPaymentResponse = read_answer(&answer.to_string())?;
        if done {
            return Ok(answer);
        }
        let shop = self.shop_for_refund(ctx, partner).await?;
        let ask = RefundAsk {
            movement: answer.movement_id,
            payment: MovementId::parse(&held.payment).map_err(|_| Fault::Damaged("movement"))?,
            shop,
            payer: PartyId::parse(&held.party).map_err(|_| Fault::Damaged("party"))?,
            amount: request.amount,
        };
        self.boundaries.step_boundary(Boundary::new(
            "market.RefundPayment",
            "send",
            Moment::BeforeSending,
        ));
        match self.outside.refund(&ask).await? {
            Sent::Accepted => Ok(answer),
            Sent::Refused(refused) => {
                self.free(ctx, &held.movement).await?;
                Err(Fault::Passed(refused))
            }
        }
    }

    /// The partner of the caller whose request is to be refunded.
    async fn refunding(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RefundPayment>,
        request: &RefundPaymentRequest,
    ) -> Result<Calling, Fault> {
        let acting = admitted.principal().acting_for();
        let whom = acting.ok_or(Fault::not_allowed())?.whom().to_string();
        let id = request.request_id.to_string();
        let row = ctx
            .read_boxed(|rx| {
                let (whom, id) = (&whom, &id);
                Box::pin(async move { rx.optional::<RefundingPartner>((whom, id)).await })
            })
            .await?;
        let (id, state, open) = row.ok_or(Fault::not_found())?;
        if open != Some(true) {
            return Err(MarketError::RefundNotPossible.into());
        }
        Ok(Calling {
            id,
            active: state == "active",
        })
    }

    /// Holds the amount, and says whether this refund is already decided.
    async fn reserve(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RefundPayment>,
        request: &RefundPaymentRequest,
        partner: &str,
    ) -> Result<(Held, bool), Fault> {
        let scope = admitted.scope().ok_or(Fault::invalid("idempotency_key"))?;
        let movement = MovementId::new(&*self.clock, &*self.random).to_string();
        let id = request.request_id.to_string();
        let amount = request.amount;
        self.boundaries.step_boundary(Boundary::new(
            "market.RefundPayment",
            "reserve",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("market.RefundPayment"), |tx| {
            let (scope, movement, id) = (&scope, &movement, &id);
            Box::pin(async move {
                let values = (
                    &**id,
                    partner,
                    &**movement,
                    &*scope.principal,
                    &*scope.key,
                    amount.minor_units(),
                    amount.currency().code(),
                );
                let row = tx.optional::<ReserveRefund>(values).await?;
                let (outcome, movement, payment, party) = row.ok_or(Fault::Damaged("refund"))?;
                let held = match (&*outcome, movement, payment, party) {
                    ("NEW" | "ASKED" | "DONE", Some(movement), Some(payment), Some(party)) => {
                        Held {
                            movement,
                            payment,
                            party,
                        }
                    }
                    ("KEY_REUSED", ..) => return Err(Fault::General(GeneralError::KeyReused)),
                    ("NOT_FOUND", ..) => return Err(Fault::not_found()),
                    _ => return Err(MarketError::RefundNotPossible.into()),
                };
                Ok::<_, Fault>((held, outcome == "DONE"))
            })
        })
        .await
    }

    /// The shop from which a refund is made, also of a suspended partner.
    async fn shop_for_refund(
        &self,
        ctx: &mut Context,
        partner: kit_ids::PartnerId,
    ) -> Result<kit_ids::ShopId, Fault> {
        let row = ctx
            .read_boxed(|rx| {
                let partner = partner.to_string();
                Box::pin(async move { rx.optional::<crate::queries::ShopOf>((&partner,)).await })
            })
            .await?;
        let shop = row
            .and_then(|row| row.0)
            .ok_or(MarketError::RefundNotPossible)?;
        kit_ids::ShopId::parse(&shop).map_err(|_| Fault::Damaged("shop"))
    }

    /// The engine refused: the amount is free again.
    async fn free(&self, ctx: &mut Context, movement: &str) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.RefundPayment",
            "free",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("market.RefundPayment"), |tx| {
            Box::pin(async move {
                tx.optional::<FinishRefund>((movement, false, 0, None))
                    .await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}
