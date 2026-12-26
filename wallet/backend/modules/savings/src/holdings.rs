// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Investments, shown only (`SAV-066`): what the provider holds for the person. The module
//! shows its transactions and the notice on risk, offers no order and no recommendation, and keeps nothing.

use jiff::ToSpan;
use kit_ids::PartyId;
use serde_json::json;

use crate::common::calendar;
use crate::fault::{Fault, NOT_FOUND};
use crate::group_view::{accepted, money_json};
use crate::ports::Outside;
use crate::{ListHoldingsRequest, ListHoldingsResponse, SavingsModule};

/// The holdings of one page.
const PAGE: usize = 100;

impl<O: Outside> SavingsModule<O> {
    pub(crate) async fn list_holdings_flow(
        &self,
        party: PartyId,
        request: ListHoldingsRequest,
    ) -> Result<ListHoldingsResponse, Fault> {
        let size = request
            .page_size
            .map_or(PAGE, |s| usize::try_from(s).unwrap_or(PAGE).clamp(1, PAGE));
        let skip = request.page_token.as_ref().map(|t| t.as_str().parse());
        let skip: usize = skip.transpose().map_err(|_| NOT_FOUND)?.unwrap_or(0);
        let held = self.outside.holdings(party).await?;
        let age = i64::from(self.outside.settings().holding_max_age_days);
        let oldest = self.outside.today().checked_sub(age.days());
        let oldest = oldest.map_err(|_| Fault::Damaged)?;
        let mut holdings = Vec::new();
        for holding in held.iter().skip(skip).take(size) {
            let value = &holding.value;
            holdings.push(accepted(json!({
                "providerCode": holding.provider, "instrumentCode": holding.instrument,
                "quantity": holding.quantity,
                "value": money_json(value.currency().code(), value.minor_units()),
                "valueDate": calendar(holding.value_date)?.to_string(),
                "sourceCode": holding.source, "old": holding.value_date < oldest,
                "documentRefs": holding.documents,
            }))?);
        }
        let done = self.outside.holding_transactions(party).await?;
        let mut transactions = Vec::new();
        for one in done.iter().skip(skip).take(size) {
            let amount = &one.amount;
            transactions.push(accepted(json!({
                "providerCode": one.provider, "instrumentCode": one.instrument,
                "kindCode": one.kind, "tradedOn": calendar(one.traded_on)?.to_string(),
                "quantity": one.quantity,
                "amount": money_json(amount.currency().code(), amount.minor_units()),
                "documentRefs": one.documents,
            }))?);
        }
        let most = held.len().max(done.len());
        let next = skip.checked_add(size).filter(|next| *next < most);
        let next = next.map(|n| kit_contract::Token::parse(&n.to_string()));
        Ok(ListHoldingsResponse {
            next_page_token: next.transpose().map_err(|_| Fault::Damaged)?,
            holdings,
            transactions,
            risk_notice_code: crate::goals::code("investment_risk")?,
        })
    }
}
