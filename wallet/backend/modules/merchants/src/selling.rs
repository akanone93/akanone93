// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How a merchant asks for money: codes, links, the code of a customer and a card (MER-030 to
//! MER-046). A code never changes the money of anybody.

use kit_contract::{Admitted, Wire};
use kit_db::Context;
use kit_errors::GeneralError;
use kit_ids::Instant;
use kit_money::Money;
use serde_json::{Value, json};

use crate::core::{Work, number, read, text};
use crate::fault::{DAMAGED, Fault};
use crate::once::Once;
use crate::ports::{CardNews, Charge, Started, TillSale};
use crate::{
    CancelLinkRequest, CancelLinkResponse, CreateDynamicCodeRequest, CreateDynamicCodeResponse,
    CreateLinkRequest, CreateLinkResponse, MerchantError, MerchantModule, Outside,
    ReplaceCodeRequest, ReplaceCodeResponse, RequestByCustomerCodeRequest,
    RequestByCustomerCodeResponse, StartCardPaymentRequest, StartCardPaymentResponse, op,
};

/// So many seconds after a moment.
pub(crate) fn after(at: Instant, seconds: u32) -> Result<Instant, Fault> {
    let later = at
        .unix_millis()
        .checked_add(i64::from(seconds).saturating_mul(1000));
    let later = later.and_then(|millis| Instant::from_unix_millis(millis).ok());
    later.ok_or(DAMAGED)
}

/// Shop, till and sums of a sale that begins at the till.
struct Asked<'a> {
    method: &'static str,
    merchant: kit_ids::MerchantId,
    till: String,
    amount: &'a Money,
    tip: i64,
}

impl<O: Outside> MerchantModule<O> {
    pub(crate) async fn new_code(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CreateDynamicCode>,
        request: CreateDynamicCodeRequest,
    ) -> Result<CreateDynamicCodeResponse, Fault> {
        let end = after(self.clock.now(), self.values().await?.code_seconds)?;
        let given = json!({"expiresAt": end.to_string()});
        self.change(ctx, admitted, &request, "create_code", given)
            .await
    }

    pub(crate) async fn new_link(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CreateLink>,
        request: CreateLinkRequest,
    ) -> Result<CreateLinkResponse, Fault> {
        let last = after(self.clock.now(), self.values().await?.link_seconds)?;
        if request.expires_at > last {
            return Err(GeneralError::InvalidRequest { field: "expiresAt" }.into());
        }
        self.change(ctx, admitted, &request, "create_link", Value::Null)
            .await
    }

    pub(crate) async fn end_link(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CancelLink>,
        request: CancelLinkRequest,
    ) -> Result<CancelLinkResponse, Fault> {
        self.change(ctx, admitted, &request, "cancel_link", Value::Null)
            .await
    }

    pub(crate) async fn new_poster(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReplaceCode>,
        request: ReplaceCodeRequest,
    ) -> Result<ReplaceCodeResponse, Fault> {
        self.change(ctx, admitted, &request, "replace_code", Value::Null)
            .await
    }

    /// The code of the customer is the approval; above the limit the customer approves on the own
    /// phone too (MER-036).
    pub(crate) async fn charge_by_code(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RequestByCustomerCode>,
        request: RequestByCustomerCodeRequest,
    ) -> Result<RequestByCustomerCodeResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.known(ctx).await? {
            return Ok(first);
        }
        let most = self.values().await?.presented_max;
        let asks = most.is_none_or(|most| request.amount.minor_units() > most);
        let asked = Asked {
            method: "scan_customer",
            merchant: request.merchant_id,
            till: request.till_id.to_string(),
            amount: &request.amount,
            tip: 0,
        };
        let wire = request.write();
        let who = self.who(ctx, admitted, &wire).await?;
        let sale = self.begin(ctx, &once, (&who.json, &wire), &asked).await?;
        self.sending("merchants.StartSale");
        let started = self
            .outside
            .charge_customer(&sale, &request.payer_code, asks)
            .await?;
        let payment = self.begun(ctx, &sale, &started).await?;
        if started == Started::Refused {
            return Err(MerchantError::CodeNotPayable.into());
        }
        let answer = RequestByCustomerCodeResponse {
            payment: read(payment)?,
            needs_approval: asks,
        };
        self.keep(ctx, &once, "merchants.KeepSale", answer).await
    }

    /// No card number comes here: the processor is told only the sum, and the money is booked when
    /// it says that the card was charged (MER-037).
    pub(crate) async fn begin_card(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::StartCardPayment>,
        request: StartCardPaymentRequest,
    ) -> Result<StartCardPaymentResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.known(ctx).await? {
            return Ok(first);
        }
        let asked = Asked {
            method: "card",
            merchant: request.merchant_id,
            till: request.till_id.to_string(),
            amount: &request.amount,
            tip: request.tip.map_or(0, kit_money::Money::minor_units),
        };
        let wire = request.write();
        let who = self.who(ctx, admitted, &wire).await?;
        let sale = self.begin(ctx, &once, (&who.json, &wire), &asked).await?;
        self.sending("merchants.StartSale");
        let started = self.outside.start_card(&sale).await?;
        let answer = StartCardPaymentResponse {
            payment: read(self.begun(ctx, &sale, &started).await?)?,
        };
        self.keep(ctx, &once, "merchants.KeepSale", answer).await
    }

    /// Notes the sale before anything is sent. The same request finds the same sale, so that a
    /// lost answer never leads to a second charge.
    async fn begin(
        &self,
        ctx: &mut Context,
        once: &Once,
        (who, request): (&Value, &Value),
        asked: &Asked<'_>,
    ) -> Result<TillSale, Fault> {
        if asked.tip < 0 {
            return Err(GeneralError::InvalidRequest { field: "tip" }.into());
        }
        let given = json!({"method": asked.method, "reference": once.reference()});
        let work = Work {
            name: "start_sale",
            who,
            request,
            given: &given,
        };
        let begun = self
            .note(ctx, "merchants.StartSale", work)
            .await?
            .ok_or(DAMAGED)?;
        let payment = begun.get("payment").ok_or(DAMAGED)?;
        Ok(TillSale {
            key: text(payment, "id")?.to_owned(),
            merchant: asked.merchant,
            shop: text(payment, "shopId")?.to_owned(),
            till: asked.till.clone(),
            amount: asked.amount.minor_units(),
            tip: asked.tip,
            currency: asked.amount.currency().code().to_owned(),
        })
    }

    /// What became of the start. A refusal ends the sale; the end of any other comes as news.
    async fn begun(
        &self,
        ctx: &mut Context,
        sale: &TillSale,
        started: &Started,
    ) -> Result<Value, Fault> {
        let request = match started {
            Started::Runs(card) => json!({"key": sale.key, "cardRef": card}),
            Started::Refused => json!({"key": sale.key, "refused": true}),
        };
        let work = Work {
            name: "name_card",
            who: &self.itself(),
            request: &request,
            given: &Value::Null,
        };
        let done = self
            .note(ctx, "merchants.NameSale", work)
            .await?
            .ok_or(DAMAGED)?;
        done.get("payment").cloned().ok_or(DAMAGED)
    }

    /// Keeps the answer of an operation whose work was done in several steps.
    pub(crate) async fn keep<A: Wire + Send + Sync>(
        &self,
        ctx: &mut Context,
        once: &Once,
        cause: &'static str,
        answer: A,
    ) -> Result<A, Fault> {
        let kept = &answer;
        self.boundaries.step_boundary(kit_flow::Boundary::new(
            cause,
            "keep",
            kit_flow::Moment::BeforeChange,
        ));
        let first = ctx
            .transaction_boxed(kit_db::Cause::operation(cause), |tx| {
                Box::pin(async move {
                    if let Some(first) = once.take::<A>(tx).await? {
                        return Ok::<_, Fault>(Some(first));
                    }
                    once.keep(tx, kept).await?;
                    Ok(None)
                })
            })
            .await?;
        Ok(first.unwrap_or(answer))
    }

    /// The end of card payments whose news has not come: asked for by their key, booked once for
    /// each reference of the processor (MER-037).
    pub(crate) async fn end_card(&self, ctx: &mut Context, due: &Value) -> Result<(), Fault> {
        let key = text(due, "key")?;
        if text(due, "method")? == "scan_customer" {
            return match self.outside.charged(key).await? {
                Charge::Open => self.sale_news(ctx, key, false).await,
                Charge::Moved(movement) => self.movement_news(ctx, movement).await,
                Charge::NotPaid => self.sale_news(ctx, key, true).await,
            };
        }
        match self.outside.card(key).await? {
            CardNews::Open => self.sale_news(ctx, key, false).await,
            CardNews::Paid { card_ref, amount } => {
                if amount != number(due, "amount")? {
                    self.outside.alert("card_amount_differs").await;
                    return Ok(());
                }
                self.sending("merchants.BookCard");
                let movement = self.outside.book_card(key, &card_ref, amount).await?;
                self.movement_news(ctx, movement).await
            }
            CardNews::NotPaid => self.sale_news(ctx, key, true).await,
        }
    }

    /// Ends a sale that was not paid, or notes that it was asked for.
    async fn sale_news(&self, ctx: &mut Context, key: &str, refused: bool) -> Result<(), Fault> {
        let work = Work {
            name: "name_card",
            who: &self.itself(),
            request: &json!({"key": key, "refused": refused}),
            given: &Value::Null,
        };
        self.note(ctx, "merchants.EndSale", work).await?;
        Ok(())
    }
}
