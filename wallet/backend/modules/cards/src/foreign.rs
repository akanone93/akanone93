// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a payment in another currency cost (`CRD-066`): both amounts and the fee as the processor
//! cleared them, the rate that follows from them, and the margin against the mid rate that the
//! institution publishes. A rate that nobody knows makes the margin unknown, never zero.

use kit_contract::Admitted;
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_money::{Currency, Money, Rate};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::module::{CardModule, person, transaction};
use crate::ports::MidRate;
use crate::queries::{DueForeign, ForeignCompared, ForeignCosts, ForeignPayments, InsertForeign};
use crate::store::{Fault, Row, message, moment};
use crate::{HandleClearingRequest, ListForeignPaymentsRequest, ListForeignPaymentsResponse, op};

/// The digits after the point of a rate that follows from two amounts.
const DIGITS: u32 = 10;
/// The lines of one page.
const PAGE: i64 = 100;
/// After this time without a mid rate the margin stays unknown.
const PATIENCE_MS: i64 = 48 * 3_600_000;

fn invalid(field: &'static str) -> Fault {
    GeneralError::InvalidRequest { field }.into()
}

/// The price of one unit of `amount` in the currency of `paid`, rounded to ten digits. Nothing
/// where it does not fit or is zero.
fn rate_of(amount: Money, paid: Money) -> Option<String> {
    let scale = |digits: u32| 10_i128.checked_pow(digits);
    let decimals = |money: Money| u32::from(money.currency().decimals());
    let above = i128::from(paid.minor_units())
        .checked_mul(scale(decimals(amount))?)?
        .checked_mul(scale(DIGITS)?)?;
    let below = i128::from(amount.minor_units()).checked_mul(scale(decimals(paid))?)?;
    let scaled = above
        .checked_add(below.checked_div(2)?)?
        .checked_div(below)?;
    let one = scale(DIGITS)?;
    let (whole, part) = (scaled.checked_div(one)?, scaled.checked_rem(one)?);
    let width = usize::try_from(DIGITS).ok()?;
    let text = format!("{whole}.{part:0width$}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    (scaled > 0 && whole < scale(18)?).then(|| text.to_owned())
}

/// Keeps what a cleared payment in another currency cost; one in the currency of the card was not
/// exchanged.
pub(crate) async fn keep(
    tx: &mut Tx<'_>,
    row: &Row,
    (processor, authorisation): (&str, Option<&str>),
    request: &HandleClearingRequest,
    now: i64,
) -> Result<(), Fault> {
    let (amount, billing) = (request.amount, request.billing_amount);
    let fee = request.fee.unwrap_or(Money::new(billing.currency(), 0));
    if amount.minor_units() <= 0 {
        return Err(invalid("amount"));
    }
    let fits = fee.currency() == billing.currency()
        && (0..billing.minor_units()).contains(&fee.minor_units());
    if amount.currency() == billing.currency() {
        return Ok(());
    }
    let paid = billing.checked_sub(fee).ok().filter(|_| fits);
    let paid = paid.ok_or(invalid("fee"))?;
    let rate = rate_of(amount, paid).ok_or(invalid("amount"))?;
    let params = (
        processor,
        request.clearing_ref.as_str(),
        &*row.id,
        &*row.holder,
        authorisation,
        amount.currency().code(),
        amount.minor_units(),
        billing.currency().code(),
        billing.minor_units(),
        fee.minor_units(),
        &*rate,
        now,
    );
    tx.run::<InsertForeign>(params).await?;
    Ok(())
}

/// One payment as it is stored.
#[derive(Deserialize)]
struct Paid {
    card: String,
    shop: Option<String>,
    amount_currency: String,
    amount: i64,
    currency: String,
    billing: i64,
    fee: i64,
    rate: String,
    reference_rate: Option<String>,
    margin: Option<i64>,
    cleared_ms: i64,
}

fn money(currency: &str, minor: &str) -> Value {
    json!({ "currencyCode": currency, "minorUnits": minor })
}

fn shown((text,): (String,)) -> Result<Value, Fault> {
    let paid: Paid = serde_json::from_str(&text).map_err(|_| Fault::Damaged("foreign payment"))?;
    let own = |minor: i64| money(&paid.currency, &minor.to_string());
    Ok(json!({
        "cardId": paid.card, "shop": paid.shop,
        "amount": money(&paid.amount_currency, &paid.amount.to_string()),
        "billingAmount": own(paid.billing), "rate": paid.rate, "fee": own(paid.fee),
        "referenceRate": paid.reference_rate, "margin": paid.margin.map(own),
        "clearedAt": moment(paid.cleared_ms)?,
    }))
}

/// What `amount` is worth at a mid rate, with the rate; nothing where the rate has ended.
fn worth(amount: Money, rate: Rate, now: kit_ids::Instant) -> Option<(String, i64)> {
    let worth = rate.convert(amount, now).ok()?;
    Some((rate.value_text(), worth.minor_units()))
}

impl CardModule {
    pub(crate) async fn foreign_payments(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListForeignPayments>,
        request: ListForeignPaymentsRequest,
    ) -> Result<ListForeignPaymentsResponse, Fault> {
        let holder = person(admitted)?.to_string();
        let (from, until) = (request.from.unix_millis(), request.until.unix_millis());
        if from >= until {
            return Err(invalid("until"));
        }
        let skipped: i64 = match &request.page_token {
            Some(token) => token.as_str().parse().map_err(|_| invalid("page_token"))?,
            None => 0,
        };
        if skipped < 0 {
            return Err(invalid("page_token"));
        }
        let name = "card.ListForeignPayments";
        let (found, costs) = transaction(&self.boundaries, ctx, name, move |tx| {
            let holder = holder.clone();
            Box::pin(async move {
                let asked = (&*holder, from, until, skipped);
                let found = tx.all::<ForeignPayments>(asked).await?;
                let costs = tx.all::<ForeignCosts>((&*holder, from, until)).await?;
                Ok((found, costs))
            })
        })
        .await?;
        let full = i64::try_from(found.len()).is_ok_and(|count| count == PAGE);
        let next = full.then(|| skipped.saturating_add(PAGE).to_string());
        let payments = found
            .into_iter()
            .map(shown)
            .collect::<Result<Vec<_>, _>>()?;
        let costs = costs
            .into_iter()
            .map(|(currency, billing, fee, margin, unknown)| {
                json!({
                    "billingAmount": money(&currency, &billing), "fee": money(&currency, &fee),
                    "margin": money(&currency, &margin), "unknown": unknown,
                })
            });
        let costs: Vec<Value> = costs.collect();
        message(json!({ "payments": payments, "costs": costs, "nextPageToken": next }))
    }

    /// Compares cleared payments with the mid rate of the institution, once each.
    pub(crate) async fn compare_foreign(&self, ctx: &mut Context) -> Result<(), Fault> {
        let due = transaction(&self.boundaries, ctx, "card.Sweep", |tx| {
            Box::pin(async move { Ok(tx.all::<DueForeign>(()).await?) })
        })
        .await?;
        if due.is_empty() {
            return Ok(());
        }
        let known = self.parts.rates.mid_rates().await.unwrap_or_default();
        let now = self.now();
        for (connector, reference, base, minor, quote, cleared) in due {
            let currency = |code: &str| {
                Currency::parse(code).map_err(|_| Fault::Damaged("currency of a payment"))
            };
            let (base, quote) = (currency(&base)?, currency(&quote)?);
            let mut rates = known.iter().map(|MidRate(rate)| *rate);
            let rate = rates.find(|rate| rate.base() == base && rate.quote() == quote);
            let found = rate.and_then(|rate| worth(Money::new(base, minor), rate, now));
            let waited = now.unix_millis().saturating_sub(cleared);
            if found.is_none() && waited < PATIENCE_MS {
                continue;
            }
            let (rate, minor) = found.unzip();
            transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
                let (connector, reference) = (connector.clone(), reference.clone());
                let rate = rate.clone();
                Box::pin(async move {
                    let params = (&*connector, &*reference, rate.as_deref(), minor);
                    tx.run::<ForeignCompared>(params).await?;
                    Ok(())
                })
            })
            .await?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use kit_money::{Currency, Money};

    use super::rate_of;

    fn rate(amount: (&str, i64), paid: (&str, i64)) -> Option<String> {
        let money = |(code, minor)| Some(Money::new(Currency::parse(code).ok()?, minor));
        rate_of(money(amount)?, money(paid)?)
    }

    // Verifies: CRD-066.
    #[test]
    fn a_rate_follows_from_both_amounts_and_their_decimals() {
        assert_eq!(rate(("USD", 1_000), ("XAF", 6_000)).as_deref(), Some("600"));
        assert_eq!(rate(("KWD", 1_500), ("USD", 489)).as_deref(), Some("3.26"));
        let third = rate(("USD", 300), ("EUR", 100));
        assert_eq!(third.as_deref(), Some("0.3333333333"));
        let up = rate(("USD", 300), ("EUR", 200));
        assert_eq!(up.as_deref(), Some("0.6666666667"));
        // Too small to be written, and too large.
        assert_eq!(rate(("USD", i64::MAX), ("EUR", 1)), None);
        assert_eq!(rate(("USD", 0), ("EUR", 1)), None);
        assert!(rate(("USD", 1), ("XAF", i64::MAX)).is_none());
    }
}
