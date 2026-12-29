// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `payment.ListPurchases`, `GetBillerStatistics` and the measure of the billers (PMT-006).

use kit_contract::{Admitted, Caller, Token, Wire};
use kit_db::{Cause, Context};
use serde_json::{Value, json};

use crate::fault::{Fault, invalid, not_found};
use crate::module::{PaymentModule, customer};
use crate::ports::Outside;
use crate::queries::{Flag, PurchasePage, Recover, Statistics};
use crate::records::{row, uuid};
use crate::{
    GetBillerStatisticsRequest, GetBillerStatisticsResponse, ListPurchasesRequest,
    ListPurchasesResponse, PaymentBillerFlagged, PaymentError, PaymentEvent, PaymentKind,
    PaymentPurchase, PaymentPurchaseState, op,
};
use kit_flow::{Boundary, Moment};

type Row = <PurchasePage as kit_db::Query>::Row;

fn purchase(row: Row) -> Result<PaymentPurchase, Fault> {
    let (
        id,
        kind,
        biller,
        masked,
        amount,
        currency,
        state,
        movement,
        receipt,
        biller_ref,
        merchant,
        at,
    ) = row;
    let damaged = || Fault::Damaged("purchase");
    let money = crate::check::stored(&currency, amount)?;
    let kind = PaymentKind::of(&kind).ok_or_else(damaged)?;
    let state = PaymentPurchaseState::of(&state).ok_or_else(damaged)?;
    let mut value = json!({
        "purchaseId": uuid(*id.as_bytes())?.as_str(), "kind": kind.write(), "billerId": biller,
        "targetMasked": masked, "amount": money.write(), "state": state.write(),
        "movementId": movement, "officialReceiptNo": receipt, "billerRef": biller_ref,
        "merchantId": merchant, "createdAt": at,
    });
    if let Some(object) = value.as_object_mut() {
        object.retain(|_, v| !matches!(v, Value::Null));
    }
    PaymentPurchase::accept(value).map_err(|_| damaged())
}

/// Whose purchases: the customer's own, or for staff the named party.
pub(crate) fn party_of<D: kit_contract::Declared>(
    admitted: &Admitted<D>,
    named: Option<&kit_ids::PartyId>,
) -> Result<String, Fault> {
    let named = named.map(ToString::to_string);
    if admitted.principal().caller() == Caller::Staff {
        return named.ok_or(invalid("party_id"));
    }
    let own = customer(admitted)?;
    if named.is_some_and(|n| n != own) {
        return Err(not_found());
    }
    Ok(own)
}

impl<O: Outside> PaymentModule<O> {
    pub(crate) async fn purchases(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListPurchases>,
        request: ListPurchasesRequest,
    ) -> Result<ListPurchasesResponse, Fault> {
        let party = party_of(admitted, request.party_id.as_ref())?;
        let size = i64::from(request.page_size.unwrap_or(20).clamp(1, 100));
        let after = request.page_token.as_ref();
        let after = after.map(|t| row(t.as_str())).transpose();
        let after = after.map_err(|_| invalid("page_token"))?;
        let party = party.as_str();
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let params = (party, after, size.saturating_add(1));
                    Ok::<_, Fault>(rx.all::<PurchasePage>(params).await?)
                })
            })
            .await?;
        let size = usize::try_from(size).map_err(|_| invalid("page_size"))?;
        let more = rows.len() > size;
        let purchases: Result<Vec<_>, Fault> = rows.into_iter().take(size).map(purchase).collect();
        let purchases = purchases?;
        let next = purchases.last().filter(|_| more);
        let next_page_token = next
            .map(|p| Token::parse(p.purchase_id.as_str()).map_err(|_| Fault::Damaged("token")))
            .transpose()?;
        Ok(ListPurchasesResponse {
            purchases,
            next_page_token,
        })
    }

    pub(crate) async fn statistics(
        &self,
        ctx: &mut Context,
        request: GetBillerStatisticsRequest,
    ) -> Result<GetBillerStatisticsResponse, Fault> {
        self.biller_of(ctx, request.biller_id).await?;
        let id = request.biller_id.to_string();
        let id = id.as_str();
        let window = i64::try_from(self.rules().biller_window.as_secs()).unwrap_or(i64::MAX);
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(
                    async move { Ok::<_, Fault>(rx.optional::<Statistics>((id, window)).await?) },
                )
            })
            .await?;
        let (payments, confirmed, failed, missing, median) =
            found.ok_or(Fault::Damaged("statistics"))?;
        let small = |n: i64| u32::try_from(n).map_err(|_| Fault::Damaged("count"));
        Ok(GetBillerStatisticsResponse {
            payments: small(payments)?,
            confirmed: small(confirmed)?,
            failed: small(failed)?,
            missing_tokens: small(missing)?,
            median_seconds: small(median)?,
        })
    }

    /// Marks billers whose failures pass `payment.billerFailureShare`, and takes the mark of
    /// the measure back when they no longer do (PMT-006). To be called by a timer.
    ///
    /// # Errors
    /// The database did not do the work.
    pub async fn measure_billers(
        &self,
        ctx: &mut Context,
    ) -> Result<(), kit_contract::Refusal<PaymentError>> {
        let rules = self.rules();
        let window = i64::try_from(rules.biller_window.as_secs()).unwrap_or(i64::MAX);
        let sample = i64::from(rules.minimum_sample);
        let share = i64::from(rules.failure_share);
        self.boundaries.step_boundary(Boundary::new(
            "payment.MeasureBillers",
            "measure_billers",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("payment.MeasureBillers"), |tx| {
            Box::pin(async move {
                for (id, value) in tx.all::<Flag>((window, sample, share)).await? {
                    let event = PaymentEvent::BillerFlagged(PaymentBillerFlagged {
                        biller_id: id.parse().map_err(|_| Fault::Damaged("biller"))?,
                        measure: crate::records::code("failure_share")?,
                        value: u32::try_from(value).map_err(|_| Fault::Damaged("share"))?,
                    });
                    kit_events::write(tx, &id, &event).await?;
                }
                tx.run::<Recover>((window, sample, share)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(())
    }
}
