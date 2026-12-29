// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money given back, and disputes (MER-060 to MER-068, MER-080 to MER-082).

use kit_contract::{Admitted, Wire};
use kit_db::Context;
use kit_ids::{PartyId, QuoteId};
use serde_json::{Value, json};

use crate::core::{Work, number, parse, read, read_id, text};
use crate::fault::{DAMAGED, Fault, NOT_FOUND};
use crate::once::Once;
use crate::ports::RefundOrder;
use crate::queries::RefundFacts;
use crate::selling::after;
use crate::{
    AcceptDisputeRequest, AcceptDisputeResponse, MerchantError, MerchantModule, Outside,
    PrepareRefundRequest, PrepareRefundResponse, SubmitEvidenceRequest, SubmitEvidenceResponse, op,
};

/// How long a quote for a refund keeps its part of the payment.
const QUOTED: u32 = 900;

impl<O: Outside> MerchantModule<O> {
    /// The part is taken from the payment first, then `movement` is asked: two persons never give
    /// back the same money (MER-060). The person approves the quote at `movement`.
    pub(crate) async fn ask_refund(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareRefund>,
        request: PrepareRefundRequest,
    ) -> Result<PrepareRefundResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.known(ctx).await? {
            return Ok(first);
        }
        let values = self.values().await?;
        let wire = request.write();
        let who = self.who(ctx, admitted, &wire).await?;
        let merchant = request.merchant_id.to_string();
        let facts = self.facts(ctx, &merchant).await?;
        let funds = self.funds(&merchant, &facts).await?;
        let given = json!({
            "reference": once.reference(), "zone": values.zone, "periodSeconds": values.refund_seconds,
            "endsAt": after(self.clock.now(), QUOTED)?.to_string(),
            "unsettled": funds.unsettled, "wallet": funds.wallet,
        });
        let work = Work {
            name: "prepare_refund",
            who: &who.json,
            request: &wire,
            given: &given,
        };
        let begun = self
            .note(ctx, "merchants.PrepareRefund", work)
            .await?
            .ok_or(DAMAGED)?;
        let refund = begun.get("refund").cloned().ok_or(DAMAGED)?;
        let id = text(&refund, "id")?.to_owned();
        let order = self.order(ctx, &id, who.person).await?.ok_or(NOT_FOUND)?;
        self.sending("merchants.PrepareRefund");
        let Some(quote) = self.outside.quote_refund(&order).await? else {
            self.refund_news(ctx, json!({"refundId": id, "state": "not_paid"}))
                .await?;
            return Err(MerchantError::RefundNotPermitted.into());
        };
        let news = json!({"refundId": id, "state": "quoted", "quoteId": quote.to_string()});
        self.refund_news(ctx, news).await?;
        let answer = PrepareRefundResponse {
            refund: read(refund)?,
            quote_id: Some(quote),
        };
        self.keep(ctx, &once, "merchants.KeepRefund", answer).await
    }

    /// What `movement` needs for a refund that is still open and was not yet sent.
    pub(crate) async fn order(
        &self,
        ctx: &mut Context,
        refund: &str,
        person: Option<PartyId>,
    ) -> Result<Option<RefundOrder>, Fault> {
        let row = crate::core::row(refund)?;
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<RefundFacts>((row,)).await?) })
            })
            .await?;
        let facts = parse(&found.and_then(|(facts,)| facts).ok_or(NOT_FOUND)?)?;
        let sent = facts.get("refundMovementId").is_some();
        if text(&facts, "state")? != "open" || sent || text(&facts, "environment")? != "live" {
            return Ok(None);
        }
        Ok(Some(RefundOrder {
            refund: refund.to_owned(),
            merchant: read_id(text(&facts, "merchantId")?)?,
            payment: read_id(text(&facts, "movementId")?)?,
            amount: number(&facts, "amount")?,
            currency: text(&facts, "currency")?.to_owned(),
            card_ref: facts
                .get("cardRef")
                .and_then(Value::as_str)
                .map(str::to_owned),
            reason: text(&facts, "reason")?.to_owned(),
            person,
        }))
    }

    /// News about a refund: the same again changes nothing.
    pub(crate) async fn refund_news(&self, ctx: &mut Context, news: Value) -> Result<(), Fault> {
        let work = Work {
            name: "note_refund",
            who: &self.itself(),
            request: &news,
            given: &Value::Null,
        };
        self.note(ctx, "merchants.NoteRefund", work).await?;
        Ok(())
    }

    /// Sends the refund of an online shop. Without an answer it stays open and counts as given
    /// back (MER-066); the worker sends the same refund again.
    pub(crate) async fn send_refund(&self, ctx: &mut Context, refund: &str) -> Result<(), Fault> {
        let Some(order) = self.order(ctx, refund, None).await? else {
            return Ok(());
        };
        self.sending("merchants.SendRefund");
        let news = match self.outside.send_refund(&order).await? {
            Some(movement) => {
                json!({"refundId": refund, "state": "sent", "movementId": movement.to_string()})
            }
            None => json!({"refundId": refund, "state": "not_paid"}),
        };
        self.refund_news(ctx, news).await
    }

    /// The quote was not used or has moved money: `movement` says it by its quote.
    pub(crate) fn quoted(quote: Option<QuoteId>, refund: Option<String>) -> Value {
        match (quote, refund) {
            (Some(quote), _) => json!({"quoteId": quote.to_string()}),
            (None, Some(refund)) => json!({"refundId": refund}),
            (None, None) => json!({}),
        }
    }

    pub(crate) async fn hand_in(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SubmitEvidence>,
        request: SubmitEvidenceRequest,
    ) -> Result<SubmitEvidenceResponse, Fault> {
        let given = json!({"accept": false});
        let answer = self
            .change(ctx, admitted, &request, "answer_dispute", given)
            .await?;
        let _later = self.run_errands(ctx).await;
        Ok(answer)
    }

    pub(crate) async fn give_in(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AcceptDispute>,
        request: AcceptDisputeRequest,
    ) -> Result<AcceptDisputeResponse, Fault> {
        let given = json!({"accept": true});
        let answer = self
            .change(ctx, admitted, &request, "answer_dispute", given)
            .await?;
        let _later = self.run_errands(ctx).await;
        Ok(answer)
    }
}
