// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the card and its controls say about a payment, before anybody is asked for money
//! (`CRD-040`).

use kit_db::Tx;

use crate::HandleAuthorisationRequest;
use crate::authorise::Authorisation;
use crate::debts::in_debt;
use crate::module::CardModule;
use crate::policy::{settle, switched};
use crate::queries::{FindAuthorisation, Spent, UsedOnce};
use crate::store::{Fault, Row, controls};

impl CardModule {
    /// The reason of §15 for a no, if the card or its controls give one.
    pub(crate) async fn refusal(
        &self,
        tx: &mut Tx<'_>,
        row: &Row,
        a: &Authorisation,
        request: &HandleAuthorisationRequest,
    ) -> Result<Option<String>, Fault> {
        let no = |reason: &str| Ok(Some(reason.to_owned()));
        if row.state != "active" {
            return no("card_state");
        }
        if in_debt(tx, &row.holder).await? {
            return no("debt");
        }
        let billing = request.billing_amount;
        let asks_money = ["payment", "cash"].contains(&request.kind.code());
        if row.kind != "wallet"
            || !asks_money
            || billing.minor_units() <= 0
            || billing.currency().code() != row.currency
        {
            return no("system");
        }
        let mut control = controls(tx, &row.id).await?;
        settle(&mut control, self.now_ms());
        if is_cash(request) && !switched(&control, 3) {
            return no("cash_machine");
        }
        let used = match a.channel.as_str() {
            "online" => Some((0, "online")),
            "contactless" => Some((2, "contactless")),
            "stripe" => Some((4, "magnetic_stripe")),
            _ => None,
        };
        if let Some((_, reason)) = used.filter(|(place, _)| !switched(&control, *place)) {
            return no(reason);
        }
        if a.country != self.settings().home_country && !switched(&control, 1) {
            return no("abroad");
        }
        if control.blocked.contains(&a.category) {
            return no("category");
        }
        if control
            .merchants
            .iter()
            .any(|m| m == request.merchant.merchant_ref.as_str())
        {
            return no("merchant_blocked");
        }
        if !control.regions.is_empty() && !control.regions.contains(&a.country) {
            return no("region");
        }
        self.over_limit(tx, row, a, &control.limits, request).await
    }

    async fn over_limit(
        &self,
        tx: &mut Tx<'_>,
        row: &Row,
        a: &Authorisation,
        own: &[Option<i64>; 3],
        request: &HandleAuthorisationRequest,
    ) -> Result<Option<String>, Fault> {
        // An authorisation that raises an earlier one counts with it for one payment.
        let mut payment = a.billing_minor;
        if let Some(earlier) = &request.increases_ref {
            let found = tx
                .optional::<FindAuthorisation>((&a.connector, earlier.as_str(), ""))
                .await?;
            let earlier = found.map(|f| Authorisation::read(&f.0)).transpose()?;
            let Some(earlier) = earlier.filter(|e| e.card_id == a.card_id && e.state == "held")
            else {
                return Ok(Some("system".to_owned()));
            };
            payment = payment.saturating_add(earlier.billing_minor);
        }
        let spent = tx.optional::<Spent>((&row.id, &a.month, &a.day)).await?;
        let (day, month, _) = spent.ok_or(Fault::Damaged("spent"))?;
        if a.single_use {
            let used = tx.optional::<UsedOnce>((&row.id,)).await?;
            if used.is_none_or(|count| count.0 > 0) {
                return Ok(Some("card_state".to_owned()));
            }
        }
        let most = self.maximum_of(row);
        let wanted = [
            ("limit_payment", payment),
            ("limit_day", day.saturating_add(a.billing_minor)),
            ("limit_month", month.saturating_add(a.billing_minor)),
        ];
        let passed = wanted
            .iter()
            .zip(own.iter().zip(most))
            .find(|((_, sum), (own, most))| {
                [**own, *most].iter().flatten().any(|limit| sum > limit)
            });
        Ok(passed.map(|((reason, _), _)| (*reason).to_owned()))
    }
}

pub(crate) fn is_cash(request: &HandleAuthorisationRequest) -> bool {
    request.channel.code() == "cash_machine" || request.kind.code() == "cash"
}
