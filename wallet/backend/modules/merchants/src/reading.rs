// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What persons, staff and other modules may see (MER-016, MER-033, MER-050 to MER-058).

use core::fmt::Write as _;

use kit_contract::{Admitted, Wire};
use kit_db::{At, Context};
use kit_errors::GeneralError;
use kit_ids::{MovementId, PartyId};
use serde_json::{Map, Value, json};

use crate::core::{parse, read, read_id, text};
use crate::fault::{DAMAGED, Fault, NOT_FOUND};
use crate::once::Once;
use crate::ports::BatchAsk;
use crate::queries::{File, Orders, Picture, Target};
use crate::{
    CheckReceiptRequest, CheckReceiptResponse, EndPayoutAccountRequest, EndPayoutAccountResponse,
    GetMerchantRequest, GetMerchantResponse, GetOwnMerchantRequest, GetOwnMerchantResponse,
    GetPaymentRequest, GetPaymentResponse, GetPosterRequest, GetPosterResponse,
    GetPriceListRequest, GetPriceListResponse, GetReportRequest, GetReportResponse,
    GetSettlementRequest, GetSettlementResponse, ListDisputesRequest, ListDisputesResponse,
    ListKeysRequest, ListKeysResponse, ListLinksRequest, ListLinksResponse, ListMerchantsRequest,
    ListMerchantsResponse, ListPaymentsRequest, ListPaymentsResponse, ListWebhooksRequest,
    ListWebhooksResponse, MerchantModule, Outside, PutPriceListRequest, PutPriceListResponse,
    ResolveCodeRequest, ResolveCodeResponse, codes, op, receipt,
};

/// Rows of a report in one file. A longer one is asked for in shorter times.
const FILE_ROWS: usize = 10_000;

fn currency_of(facts: &Value) -> Result<&str, Fault> {
    text(facts, "currency")
}

/// The wire form of a sum.
fn sum(currency: &str, minor: i64) -> Result<Value, Fault> {
    let currency = kit_money::Currency::parse(currency).map_err(|_| DAMAGED)?;
    Ok(kit_money::Money::new(currency, minor).write())
}

impl<O: Outside> MerchantModule<O> {
    /// The merchant of the caller. The rights in it are asked for as for the record itself.
    pub(crate) async fn own(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetOwnMerchant>,
        _: GetOwnMerchantRequest,
    ) -> Result<GetOwnMerchantResponse, Fault> {
        let merchant_id = self.own_merchant(ctx, admitted.principal()).await?;
        let request = json!({"merchantId": merchant_id.to_string()});
        let who = self.who(ctx, admitted, &request).await?;
        self.read_as(ctx, "get_merchant", (&who.json, &request, &Value::Null))
            .await?;
        Ok(GetOwnMerchantResponse { merchant_id })
    }

    pub(crate) async fn merchant(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetMerchant>,
        request: GetMerchantRequest,
    ) -> Result<GetMerchantResponse, Fault> {
        let mut answer = self
            .reading(ctx, admitted, &request, "get_merchant", Value::Null)
            .await?;
        if request.with_open_items {
            let id = request.merchant_id.to_string();
            let facts = self.facts(ctx, &id).await?;
            let funds = self.funds(&id, &facts).await?;
            let currency = currency_of(&facts)?;
            let mut items = facts.get("items").and_then(Value::as_array).cloned();
            let held = [
                ("UNSETTLED", funds.unsettled),
                ("WALLET", funds.wallet),
                ("RESERVE", funds.reserve.saturating_add(funds.held)),
            ];
            for (kind, amount) in held.into_iter().filter(|(_, amount)| *amount != 0) {
                items.get_or_insert_default().push(json!({
                    "kind": format!("MERCHANT_OPEN_ITEM_KIND_{kind}"), "count": 1,
                    "amount": sum(currency, amount)?,
                }));
            }
            let fields = answer.as_object_mut().ok_or(DAMAGED)?;
            fields.insert("openItems".to_owned(), json!(items.unwrap_or_default()));
        }
        read(answer)
    }

    async fn page(&self) -> Result<Value, Fault> {
        Ok(json!({"page": self.values().await?.page}))
    }

    pub(crate) async fn merchants(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListMerchants>,
        request: ListMerchantsRequest,
    ) -> Result<ListMerchantsResponse, Fault> {
        let given = self.page().await?;
        read(
            self.reading(ctx, admitted, &request, "list_merchants", given)
                .await?,
        )
    }

    pub(crate) async fn links(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListLinks>,
        request: ListLinksRequest,
    ) -> Result<ListLinksResponse, Fault> {
        let given = self.page().await?;
        read(
            self.reading(ctx, admitted, &request, "list_links", given)
                .await?,
        )
    }

    pub(crate) async fn payments(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListPayments>,
        request: ListPaymentsRequest,
    ) -> Result<ListPaymentsResponse, Fault> {
        let given = self.page().await?;
        read(
            self.reading(ctx, admitted, &request, "list_payments", given)
                .await?,
        )
    }

    pub(crate) async fn payment(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPayment>,
        request: GetPaymentRequest,
    ) -> Result<GetPaymentResponse, Fault> {
        read(
            self.reading(ctx, admitted, &request, "get_payment", Value::Null)
                .await?,
        )
    }

    /// A mistyped code is like one of another merchant (MER-053).
    pub(crate) async fn receipt_check(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CheckReceipt>,
        request: CheckReceiptRequest,
    ) -> Result<CheckReceiptResponse, Fault> {
        let found = self
            .reading(ctx, admitted, &request, "check_receipt", Value::Null)
            .await;
        if !receipt::proper(request.receipt_code.as_str()) {
            return Err(found.err().unwrap_or(NOT_FOUND));
        }
        read(found?)
    }

    pub(crate) async fn prices(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPriceList>,
        request: GetPriceListRequest,
    ) -> Result<GetPriceListResponse, Fault> {
        read(
            self.reading(ctx, admitted, &request, "get_price_list", Value::Null)
                .await?,
        )
    }

    pub(crate) async fn set_prices(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PutPriceList>,
        request: PutPriceListRequest,
    ) -> Result<PutPriceListResponse, Fault> {
        let given = json!({"most": self.values().await?.price_list_max});
        self.change(ctx, admitted, &request, "put_price_list", given)
            .await
    }

    pub(crate) async fn disputes(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListDisputes>,
        request: ListDisputesRequest,
    ) -> Result<ListDisputesResponse, Fault> {
        let given = self.page().await?;
        read(
            self.reading(ctx, admitted, &request, "list_disputes", given)
                .await?,
        )
    }

    pub(crate) async fn keys(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListKeys>,
        request: ListKeysRequest,
    ) -> Result<ListKeysResponse, Fault> {
        read(
            self.reading(ctx, admitted, &request, "list_keys", Value::Null)
                .await?,
        )
    }

    pub(crate) async fn webhooks(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListWebhooks>,
        request: ListWebhooksRequest,
    ) -> Result<ListWebhooksResponse, Fault> {
        read(
            self.reading(ctx, admitted, &request, "list_webhooks", Value::Null)
                .await?,
        )
    }

    /// The poster is drawn for the code in force and never for a void one (MER-044).
    pub(crate) async fn poster_part(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetPoster>,
        request: GetPosterRequest,
    ) -> Result<GetPosterResponse, Fault> {
        let mut answer = self
            .reading(ctx, admitted, &request, "poster", Value::Null)
            .await?;
        let values = self.values().await?;
        let code = answer.get_mut("code").ok_or(DAMAGED)?;
        let named = &*text(code, "id")?.to_owned();
        let about = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<Picture>((named,)).await?) })
            })
            .await?;
        let about = parse(&about.and_then(|(about,)| about).ok_or(DAMAGED)?)?;
        codes::write(&values, &about, code)?;
        let shown = json!({"name": about.get("name"), "number": about.get("number")}).to_string();
        let code = answer.get("code").ok_or(DAMAGED)?;
        let (id, content) = (text(code, "id")?, text(code, "content")?);
        let part = &self.outside;
        let part = part.poster(id, &shown, content, request.position).await?;
        Ok(GetPosterResponse {
            last: part.as_ref().is_none_or(|(_, last)| *last),
            part: part.map(|(part, _)| part),
            code: read(code.clone())?,
        })
    }

    /// Who is paid and how much (MER-033). The code moves no money and names no person.
    pub(crate) async fn resolve(
        &self,
        ctx: &mut Context,
        _admitted: &Admitted<op::ResolveCode>,
        request: ResolveCodeRequest,
    ) -> Result<ResolveCodeResponse, Fault> {
        let asked = codes::asked(&self.values().await?, request.code.as_str())?.to_string();
        let (asked, at) = (&*asked, At(self.clock.now()));
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<Target>((asked, at)).await?) })
            })
            .await?;
        let target = parse(&found.and_then(|(target,)| target).ok_or(DAMAGED)?)?;
        read(json!({"target": target}))
    }

    /// Batches as `settlement` has them, with the order numbers that this module knows
    /// (MER-055).
    pub(crate) async fn settlement(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetSettlement>,
        request: GetSettlementRequest,
    ) -> Result<GetSettlementResponse, Fault> {
        let wire = request.write();
        let who = self.who(ctx, admitted, &wire).await?;
        // The place of the caller in the merchant, before anything is asked elsewhere.
        let place = json!({"merchantId": request.merchant_id.to_string()});
        self.read_as(ctx, "get_price_list", (&who.json, &place, &Value::Null))
            .await?;
        let id = request.merchant_id.to_string();
        let facts = self.facts(ctx, &id).await?;
        let party: PartyId = read_id(text(&facts, "partyId")?)?;
        let ask = BatchAsk {
            batch: request.batch_id,
            from: request.from_date.as_ref().map(ToString::to_string),
            to: request.to_date.as_ref().map(ToString::to_string),
            page: request.page_token.as_ref().map(|t| t.as_str().to_owned()),
        };
        let mut found = self.outside.batches(party, &ask).await?.ok_or(NOT_FOUND)?;
        let movements: Vec<String> = found
            .lines
            .iter()
            .filter_map(|line| line.movement_id.map(|id: MovementId| id.to_string()))
            .collect();
        let movements = &*movements.join(",");
        let (orders,) = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<Orders>((movements,)).await?) })
            })
            .await?
            .ok_or(DAMAGED)?;
        let orders = parse(&orders)?;
        for line in &mut found.lines {
            let id = line
                .movement_id
                .map_or_else(String::new, |id| id.to_string());
            line.order_reference = orders.get(&id).cloned().map(read).transpose()?;
        }
        let funds = self.funds(&id, &facts).await?;
        let currency = currency_of(&facts)?;
        Ok(GetSettlementResponse {
            batches: found.batches,
            lines: found.lines,
            reserve: read(sum(currency, funds.reserve)?)?,
            held: read(sum(currency, funds.held)?)?,
            next_page_token: found.next.map(Value::String).map(read).transpose()?,
        })
    }

    pub(crate) async fn end_destination(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::EndPayoutAccount>,
        request: EndPayoutAccountRequest,
    ) -> Result<EndPayoutAccountResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.known(ctx).await? {
            return Ok(first);
        }
        let wire = request.write();
        let who = self.who(ctx, admitted, &wire).await?;
        let place = json!({"merchantId": request.merchant_id.to_string()});
        self.read_as(ctx, "get_price_list", (&who.json, &place, &Value::Null))
            .await?;
        let facts = self.facts(ctx, &request.merchant_id.to_string()).await?;
        let party = read_id(text(&facts, "partyId")?)?;
        let destination = request.destination_id.as_str();
        self.sending("merchants.EndPayoutAccount");
        let reference = once.reference();
        let ended = self.outside.end_payout(&reference, party, destination);
        if !ended.await? {
            return Err(NOT_FOUND);
        }
        let answer = EndPayoutAccountResponse { ended: true };
        self.keep(ctx, &once, "merchants.EndPayoutAccount", answer)
            .await
    }

    /// Totals of what the caller may see (MER-056 to MER-058), or the same as one file.
    pub(crate) async fn report(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetReport>,
        request: GetReportRequest,
    ) -> Result<GetReportResponse, Fault> {
        let values = self.values().await?;
        let page = if request.as_file {
            FILE_ROWS
        } else {
            usize::try_from(values.page).unwrap_or(1)
        };
        let given = json!({"zone": values.zone, "page": page});
        let mut answer = self
            .reading(ctx, admitted, &request, "report", given)
            .await?;
        if !request.as_file {
            return read(answer);
        }
        let fields = answer.as_object_mut().ok_or(DAMAGED)?;
        if fields.contains_key("nextPageToken") {
            return Err(GeneralError::InvalidRequest { field: "toDate" }.into());
        }
        let table = &*table(fields)?;
        let (content, hash) = ctx
            .read_boxed(|tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<File>((table,)).await?) })
            })
            .await?
            .ok_or(DAMAGED)?;
        fields.insert("rows".to_owned(), json!([]));
        let head = json!({
            "kind": "merchant_report", "mediaType": "text/csv",
            "sizeBytes": table.len().to_string(), "sha256": hash,
        });
        let file = json!({"position": 0, "content": content, "head": head});
        fields.insert("file".to_owned(), file);
        read(answer)
    }
}

/// Columns of a report, by the names of the interface.
const COLUMNS: [&str; 8] = [
    "gross",
    "tips",
    "fees",
    "taxes",
    "net",
    "refunds",
    "cashEntered",
    "payments",
];

/// The rows as a table with commas. A cell begins only with a letter, a digit or a minus of a
/// number, so that no program reads it as a formula.
fn table(answer: &Map<String, Value>) -> Result<String, Fault> {
    let rows = answer
        .get("rows")
        .and_then(Value::as_array)
        .ok_or(DAMAGED)?;
    let mut out = format!("key,currency,{}\r\n", COLUMNS.join(","));
    for row in rows.iter().chain(answer.get("total")) {
        let key: String = text(row, "key")?
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || "_.:-/ ".contains(*c))
            .collect();
        let key = key.trim_start_matches(['-', ' ', '.', ':', '/', '_']);
        let mut cells = String::new();
        let mut currency = "";
        for column in COLUMNS {
            let cell = row.get(column).ok_or(DAMAGED)?;
            if let Some(code) = cell.get("currency").and_then(Value::as_str) {
                currency = code;
            }
            let minor = cell.get("minorUnits").unwrap_or(cell);
            let shown = minor
                .as_str()
                .map_or_else(|| minor.to_string(), str::to_owned);
            write!(cells, ",{shown}").map_err(|_| DAMAGED)?;
        }
        write!(out, "{key},{currency}{cells}\r\n").map_err(|_| DAMAGED)?;
    }
    Ok(out)
}
