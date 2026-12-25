// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `payment.ListBillers`, `ListProducts` and `SetBillerState`.

use kit_contract::{Admitted, Caller, Code, Token, Wire};
use kit_db::{Context, Tx};
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::biller::{load, view};
use crate::fault::{Fault, invalid};
use crate::module::{PaymentModule, Reading};
use crate::once::{Once, answer};
use crate::ports::Outside;
use crate::queries::{BillerRows, ProductRows, SetState};
use crate::text::found;
use crate::{
    ListBillersRequest, ListBillersResponse, ListProductsRequest, ListProductsResponse,
    PaymentBiller, PaymentBillerState, PaymentError, PaymentProduct, SetBillerStateRequest,
    SetBillerStateResponse, op,
};

/// One page of the billers that match, after the one of the page token.
fn page(
    all: Vec<PaymentBiller>,
    request: &ListBillersRequest,
) -> Result<ListBillersResponse, Fault> {
    let size = request.page_size.unwrap_or(20).clamp(1, 100);
    let size = usize::try_from(size).map_err(|_| invalid("page_size"))?;
    let query = request.query.as_ref().map(|q| q.reveal_for(&Reading));
    let after = request.page_token.as_ref().map(Token::as_str);
    let mut billers: Vec<PaymentBiller> = all
        .into_iter()
        .filter(|b| after.is_none_or(|a| b.biller_id.to_string().as_str() > a))
        .filter(|b| {
            query.is_none_or(|q| {
                // Over USSD a biller is chosen by its code (PMT-070).
                b.ussd_code.as_ref().is_some_and(|code| code.as_str() == q)
                    || b.names
                        .iter()
                        .any(|n| found(q, n.text.reveal_for(&Reading)))
            })
        })
        .take(size.saturating_add(1))
        .collect();
    let more = billers.len() > size;
    billers.truncate(size);
    let last = billers.last().filter(|_| more);
    let next_page_token = last
        .map(|b| Token::parse(&b.biller_id.to_string()).map_err(|_| Fault::Damaged("token")))
        .transpose()?;
    Ok(ListBillersResponse {
        billers,
        next_page_token,
    })
}

fn product(
    biller: &str,
    row: (String, String, i64, String, String),
) -> Result<PaymentProduct, Fault> {
    let (id, details, price, currency, state) = row;
    let damaged = || Fault::Damaged("product");
    let details: Value = serde_json::from_str(&details).map_err(|_| damaged())?;
    let currency = Currency::parse(&currency).map_err(|_| damaged())?;
    let mut value = json!({
        "productId": id, "billerId": biller, "names": details.get("names"),
        "price": Money::new(currency, price).write(),
        "state": if state == "offered" {
            "PAYMENT_PRODUCT_STATE_OFFERED"
        } else {
            "PAYMENT_PRODUCT_STATE_WITHDRAWN"
        },
    });
    if let Some((object, validity)) = value.as_object_mut().zip(details.get("validity"))
        && !validity.is_null()
    {
        object.insert("validity".to_owned(), validity.clone());
    }
    PaymentProduct::accept(value).map_err(|_| damaged())
}

/// The states that staff may set from a state (§3.1).
fn may_set(from: PaymentBillerState, to: PaymentBillerState) -> bool {
    use PaymentBillerState::{Active, Disturbed, Stopped};
    matches!(
        (from, to),
        (Active, Disturbed | Stopped) | (Disturbed, Active | Stopped) | (Stopped, Active)
    )
}

impl<O: Outside> PaymentModule<O> {
    pub(crate) async fn billers(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListBillers>,
        request: ListBillersRequest,
    ) -> Result<ListBillersResponse, Fault> {
        // Staff see stopped billers too; a customer is not offered one (PMT-005).
        let all = admitted.principal().caller() == Caller::Staff;
        let category = request.category.as_ref().map(Code::as_str);
        let region = request.region.as_ref().map(Code::as_str);
        let kind = request.kind.map(crate::PaymentKind::code);
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let params = (category, region, kind, all);
                    Ok::<_, Fault>(rx.all::<BillerRows>(params).await?)
                })
            })
            .await?;
        let billers: Result<Vec<_>, Fault> = rows
            .iter()
            .map(|(id, details, source, state)| view(id, details, source, state))
            .collect();
        page(billers?, &request)
    }

    pub(crate) async fn products(
        &self,
        ctx: &mut Context,
        request: ListProductsRequest,
    ) -> Result<ListProductsResponse, Fault> {
        let id = request.biller_id.to_string();
        let id = id.as_str();
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let biller = load(rx, id).await?;
                    if biller.shown.state == PaymentBillerState::Stopped {
                        return Err(PaymentError::BillerNotAvailable.into());
                    }
                    Ok::<_, Fault>(rx.all::<ProductRows>((id,)).await?)
                })
            })
            .await?;
        let products: Result<Vec<_>, Fault> =
            rows.into_iter().map(|row| product(id, row)).collect();
        Ok(ListProductsResponse {
            products: products?,
        })
    }

    pub(crate) async fn set_state(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetBillerState>,
        request: SetBillerStateRequest,
    ) -> Result<SetBillerStateResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = once.take(tx).await? {
            return answer(&first);
        }
        let id = request.biller_id.to_string();
        let mut biller = load(tx, &id).await?;
        let (from, to) = (biller.shown.state, request.state);
        if from != to {
            if !may_set(from, to) {
                return Err(invalid("state"));
            }
            let params = (&*id, to.code(), "staff", request.reason.as_str());
            tx.all::<SetState>(params).await?;
            biller.shown.state = to;
        }
        let response = SetBillerStateResponse {
            biller: biller.shown,
        };
        once.keep(tx, &response.write().to_string()).await?;
        Ok(response)
    }
}
