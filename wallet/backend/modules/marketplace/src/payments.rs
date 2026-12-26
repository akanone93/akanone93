// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payment requests as the partner sees them (`MKT-040`, `MKT-044`).

use kit_contract::Admitted;
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, PartnerId, PaymentRequestId};
use kit_money::{Currency, Money};

use crate::module::read_answer;
use crate::once::Once;
use crate::queries::{
    AddNotice, CancelRequest, ExpireRequests, ListPaymentRows, LockRequest, PaymentState,
    RequestPaymentOf,
};
use crate::{
    CancelPaymentRequest, CancelPaymentResponse, Fault, GetPaymentStateRequest,
    GetPaymentStateResponse, ListPaymentsRequest, ListPaymentsResponse, MarketError, MarketEvent,
    MarketModule, MarketPaymentFinished, MarketPaymentState, RequestPaymentRequest,
    RequestPaymentResponse, op,
};

/// Entries of one page.
const PAGE: usize = 100;

/// The row of a request, locked until the end of the transaction.
pub(crate) struct Locked {
    pub(crate) id: String,
    pub(crate) partner: String,
    pub(crate) app: String,
    pub(crate) state: String,
    pub(crate) party: Option<String>,
    pub(crate) quote: Option<String>,
    pub(crate) movement: Option<String>,
    pub(crate) amount: Money,
    /// What a coupon takes off the amount.
    pub(crate) discount: i64,
    pub(crate) payable: bool,
    pub(crate) quoted: bool,
}

pub(crate) async fn lock(
    tx: &mut Tx<'_>,
    id: Option<&str>,
    movement: Option<&str>,
) -> Result<Option<Locked>, Fault> {
    let row = tx.optional::<LockRequest>((id, movement)).await?;
    let Some(row) = row else { return Ok(None) };
    let (
        id,
        partner,
        app,
        state,
        party,
        quote,
        movement,
        currency,
        amount,
        discount,
        payable,
        quoted,
    ) = row;
    let currency = Currency::parse(&currency).map_err(|_| Fault::Damaged("currency"))?;
    Ok(Some(Locked {
        id,
        partner,
        app,
        state,
        party,
        quote,
        movement,
        amount: Money::new(currency, amount),
        discount,
        payable,
        quoted,
    }))
}

impl Locked {
    /// What the customer pays: the amount less the discount.
    pub(crate) fn total(&self) -> Money {
        let left = self.amount.minor_units().saturating_sub(self.discount);
        Money::new(self.amount.currency(), left)
    }

    /// Whether this person may open the review sheet: nobody else holds it.
    pub(crate) fn open_to(&self, person: &str) -> bool {
        let own = self.party.as_deref() == Some(person);
        let free = self.state == "open" || (self.state == "reviewing" && (own || !self.quoted));
        self.payable && free
    }
}

/// Publishes the final state and leaves the signed notice for the partner (`MKT-044`).
pub(crate) async fn finished(
    tx: &mut Tx<'_>,
    request: &str,
    partner: &str,
    movement: Option<MovementId>,
    state: MarketPaymentState,
) -> Result<(), Fault> {
    let event = MarketEvent::PaymentFinished(MarketPaymentFinished {
        request_id: PaymentRequestId::parse(request).map_err(|_| Fault::Damaged("request"))?,
        partner_id: PartnerId::parse(partner).map_err(|_| Fault::Damaged("partner"))?,
        movement_id: movement,
        state,
    });
    kit_events::write(tx, request, &event).await?;
    tx.run::<AddNotice>((partner, "payment", request, state.code()))
        .await?;
    Ok(())
}

impl MarketModule {
    pub(crate) async fn ask_payment(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RequestPayment>,
        request: &RequestPaymentRequest,
    ) -> Result<RequestPaymentResponse, Fault> {
        let partner = self.calling_in(tx, admitted).await?;
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let id = PaymentRequestId::new(&*self.clock, &*self.random).to_string();
        let app = request.mini_app_id.to_string();
        let description = request.description_ref.map(|d| d.to_string());
        let values = (
            &*id,
            &*partner,
            &*app,
            request.amount.currency().code(),
            request.amount.minor_units(),
            request.reference.as_str(),
            description.as_deref(),
            request
                .return_data
                .as_ref()
                .map(kit_contract::Token::as_str),
            i64::from(self.settings.request_seconds),
        );
        let row = tx.optional::<RequestPaymentOf>(values).await?;
        let answer: RequestPaymentResponse = match row.ok_or(Fault::Damaged("request"))? {
            (outcome, Some(id), Some(expires)) if outcome == "NEW" || outcome == "SAME" => {
                let text = serde_json::json!({ "requestId": id, "expiresAt": expires });
                read_answer(&text.to_string())?
            }
            (outcome, ..) => {
                return Err(match &*outcome {
                    "CONFLICT" => MarketError::ReferenceConflict.into(),
                    "NOT_FOUND" => Fault::not_found(),
                    "KEY" => MarketError::PartnerRequestRefused.into(),
                    "STOPPED" => MarketError::ServiceStopped.into(),
                    "CURRENCY" => Fault::invalid("amount"),
                    "LIMIT" => MarketError::PartnerLimit.into(),
                    _ => Fault::Damaged("outcome"),
                });
            }
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn payment_state(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPaymentState>,
        request: &GetPaymentStateRequest,
    ) -> Result<GetPaymentStateResponse, Fault> {
        let partner = self.calling(ctx, admitted).await?.id;
        let id = request.request_id.to_string();
        let row = ctx
            .read_boxed(|rx| {
                let (id, partner) = (&id, &partner);
                Box::pin(async move { rx.optional::<PaymentState>((id, partner)).await })
            })
            .await?;
        read_answer(&row.ok_or(Fault::not_found())?.0)
    }

    pub(crate) async fn cancel(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CancelPayment>,
        request: &CancelPaymentRequest,
    ) -> Result<CancelPaymentResponse, Fault> {
        let partner = self.calling_in(tx, admitted).await?;
        let once = Once::of(admitted, request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let id = request.request_id.to_string();
        let found = lock(tx, Some(&id), None).await?;
        let found = found.filter(|row| row.partner == partner);
        let found = found.ok_or(Fault::not_found())?;
        if found.state != "open" || !found.payable {
            return Err(MarketError::RequestNotPayable.into());
        }
        tx.run::<CancelRequest>((&id,)).await?;
        let state = MarketPaymentState::Cancelled;
        finished(tx, &id, &partner, None, state).await?;
        let answer = CancelPaymentResponse { state };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    /// Ends the requests whose time has passed and frees those whose quote has ended, at most
    /// 100 in one run, and says how many expired.
    ///
    /// # Errors
    /// Those of the database.
    pub async fn expire_requests(&self, ctx: &mut Context) -> Result<usize, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "market.requestLifetime",
            "expire",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::job("market.requestLifetime"), |tx| {
            Box::pin(async move {
                let rows = tx.all::<ExpireRequests>((100,)).await?;
                for (request, partner) in &rows {
                    let state = MarketPaymentState::Expired;
                    finished(tx, request, partner, None, state).await?;
                }
                Ok::<_, Fault>(rows.len())
            })
        })
        .await
    }

    pub(crate) async fn payments(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListPayments>,
        request: &ListPaymentsRequest,
    ) -> Result<ListPaymentsResponse, Fault> {
        let partner = request.partner_id.to_string();
        self.may_read(ctx, admitted, &partner).await?;
        let after = request.page_token.as_ref().map(|t| t.as_str().to_owned());
        let limit = i64::try_from(PAGE).map_err(|_| Fault::Damaged("page"))?;
        let rows = ctx
            .read_boxed(|rx| {
                let (partner, after) = (&partner, after.as_deref());
                Box::pin(async move { rx.all::<ListPaymentRows>((partner, after, limit)).await })
            })
            .await?;
        self.page("payments", &rows, PAGE)
    }
}
