// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `fx_conversion`: between two wallets of one person in two currencies. The rate of the quote
//! holds until the quote ends, and no quote outlives its rate.

use kit_db::{RowId, Tx};
use kit_ids::{Instant, PartyId};
use kit_money::{Currency, Money, Rate};
use pricing_limits::{Facts, PricingFault, PricingRefusal};

use crate::engine::{Fault, wallet_of};
use crate::payee::REMIT;
use crate::quote::New;
use crate::stored::Stored;
use crate::{Engine, MovementAmountMode, MovementError, QuoteRequest};

/// The type of an exchange.
pub(crate) const EXCHANGE: &str = "fx_conversion";

/// What an exchange gives.
#[derive(Debug, Clone)]
pub(crate) struct Exchanged {
    /// What arrives, in the other currency.
    pub(crate) received: Money,
    /// What the institution keeps of the given amount, rounded down.
    pub(crate) margin: Money,
    /// The rate as the person sees it, margin included.
    pub(crate) text: String,
}

impl Exchanged {
    pub(crate) fn text_of(from: Currency, to: Currency, value: &str) -> String {
        format!("1 {} = {value} {}", from.code(), to.code())
    }
}

impl Engine {
    /// The exchange of a quote of that type, which then ends no later than its rate.
    pub(crate) async fn drawn_exchange(
        &self,
        tx: &mut Tx<'_>,
        request: &QuoteRequest,
        (party, destination): (PartyId, RowId),
        facts: &Facts,
        new: &mut New,
    ) -> Result<Option<(Exchanged, Rate, i32)>, Fault> {
        let kind = request.movement_type.as_str();
        if kind != EXCHANGE && kind != REMIT {
            return Ok(None);
        }
        if request.amount_mode != MovementAmountMode::Send {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let to = if kind == REMIT {
            self.paid_in(tx, party, destination).await?
        } else {
            let into = wallet_of(&request.destination, "destination")?;
            self.parts
                .wallets
                .balance(tx, into)
                .await?
                .booked
                .currency()
        };
        let (given, rate, ppm, ends) = self.exchanged(tx, facts, request.amount, to).await?;
        new.expires = new.expires.min(ends);
        Ok(Some((given, rate, ppm)))
    }

    /// The exchange of this amount into the currency `to`, the rate, the margin in parts of a
    /// million and the moment at which the rate is over.
    pub(crate) async fn exchanged(
        &self,
        tx: &mut Tx<'_>,
        facts: &Facts,
        amount: Money,
        to: Currency,
    ) -> Result<(Exchanged, Rate, i32, Instant), Fault> {
        let from = amount.currency();
        if from == to {
            return Err(MovementError::DestinationNotUsable.into());
        }
        let terms = self.parts.configuration.exchange(from, to);
        let terms = terms.ok_or(MovementError::TypeNotAvailable)?;
        let pricing = &self.parts.pricing;
        let usable = pricing
            .usable_rate(tx, from, to, terms.rate_max_age_ms)
            .await?;
        let amount = amount.require_positive()?;
        let parts = terms.margins.margin(amount, to, facts)?;
        let quote = pricing_limits::exchange(usable.mid, parts, amount, usable.ends_at)?;
        let kept = i128::from(amount.money().minor_units())
            .checked_mul(i128::from(parts.parts()))
            .and_then(|units| units.checked_div(1_000_000))
            .and_then(|units| i64::try_from(units).ok());
        let kept = kept.ok_or(PricingFault::from(PricingRefusal::RateNotAvailable))?;
        let exchanged = Exchanged {
            received: quote.received,
            margin: Money::new(from, kept),
            text: Exchanged::text_of(from, to, &quote.rate.value_text()),
        };
        Ok((exchanged, quote.rate, parts.parts(), usable.ends_at))
    }
}

impl Engine {
    /// A quoted exchange is carried out only while the pair still has a usable rate: a pair
    /// that was stopped since books nothing, also not at the quoted rate (PRL-021).
    pub(crate) async fn still_exchanged(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
    ) -> Result<(), Fault> {
        let Some(given) = &stored.exchange else {
            return Ok(());
        };
        let (from, to) = (stored.movement.amount.currency(), given.received.currency());
        let terms = self.parts.configuration.exchange(from, to);
        let terms = terms.ok_or(MovementError::TypeNotAvailable)?;
        let pricing = &self.parts.pricing;
        pricing
            .usable_rate(tx, from, to, terms.rate_max_age_ms)
            .await?;
        Ok(())
    }
}

/// The act of the content of a payment of this type.
pub(crate) fn act(movement_type: &str) -> &'static str {
    match movement_type {
        "own_transfer" | "fx_conversion" => "payment_own",
        crate::goal::INTO => "savings_put_in",
        crate::goal::OUT_OF => "savings_take_out",
        "bill_payment" | "prepaid_purchase" => "payment_bill",
        "airtime_purchase" => "payment_airtime",
        "partner_payment" => "payment_partner",
        crate::definitions::CASH_BY_CODE | crate::counter::CASH_OUT => "cash_out",
        crate::counter::CASH_IN => "cash_in",
        crate::counter::FLOAT_TRANSFER => "float_send",
        "merchant_payment" => "payment_shop",
        "refund" => "payment_refund",
        _ => "payment_send",
    }
}
