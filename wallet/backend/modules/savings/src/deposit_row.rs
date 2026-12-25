// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A deposit as the database holds it, and the calculations on it.

use jiff::ToSpan;
use jiff::civil::Date;
use kit_ids::{BusinessDate, PartyId, SavingsId};
use kit_money::{Currency, Money};
use serde::Deserialize;

use crate::common::{date, id};
use crate::fault::Fault;
use crate::{
    DayCount, ProductTerms, SavingsDepositState, SavingsMaturityChoice, posting, year_days,
};

/// A deposit as the database holds it.
#[derive(Clone, Deserialize)]
pub(crate) struct Deposit {
    pub(crate) id: String,
    pub(crate) owner_party: String,
    pub(crate) source_wallet: String,
    pub(crate) currency: String,
    pub(crate) amount: i64,
    pub(crate) remaining: i64,
    pub(crate) rate_ppm: i32,
    pub(crate) early_rate_ppm: i32,
    pub(crate) tax_ppm: i32,
    day_count: String,
    pub(crate) partial_allowed: bool,
    pub(crate) minimum: i64,
    pub(crate) terms_version: u32,
    pub(crate) product_code: String,
    pub(crate) term_days: u32,
    pub(crate) opened_on: String,
    pub(crate) matures_on: String,
    pub(crate) choice: String,
    pub(crate) connected: bool,
    pub(crate) state: String,
    pub(crate) verification_code: String,
    pub(crate) request_key: String,
    pub(crate) request_content: String,
    pub(crate) certificate_ref: Option<String>,
    pub(crate) closings: u32,
    pub(crate) close_key: Option<String>,
    pub(crate) close_amount: Option<i64>,
    pub(crate) close_interest: Option<i64>,
    pub(crate) close_tax: Option<i64>,
    pub(crate) ended_on: Option<String>,
}

pub(crate) fn day_count_word(day_count: DayCount) -> &'static str {
    match day_count {
        DayCount::Actual365 => "actual_365",
        DayCount::Actual360 => "actual_360",
        DayCount::ActualActual => "actual_actual",
    }
}

/// The accrued interest of a fixed rate on each day from `from` up to but without `to`.
pub(crate) fn fixed_accrual(
    amount: i64,
    rate_ppm: i32,
    decimals: u8,
    day_count: DayCount,
    from: Date,
    to: Date,
) -> Option<i128> {
    let scale = 10_i128.checked_pow(12_u32.checked_sub(u32::from(decimals))?)?;
    let yearly = i128::from(amount).checked_mul(i128::from(rate_ppm))?;
    let yearly = yearly.checked_mul(scale)?;
    let mut sum: i128 = 0;
    for day in from.series(1.day()).take_while(|d| *d < to) {
        let divisor = year_days(day_count, day).checked_mul(1_000_000)?;
        sum = sum.checked_add(yearly.checked_div(divisor)?)?;
    }
    Some(sum)
}

impl Deposit {
    /// Whether it succeeds a matured deposit: its money is already there.
    pub(crate) fn renewal(&self) -> bool {
        self.request_key.starts_with("renew:")
    }

    pub(crate) fn id(&self) -> Result<SavingsId, Fault> {
        id!(SavingsId, &self.id)
    }

    pub(crate) fn owner(&self) -> Result<PartyId, Fault> {
        id!(PartyId, &self.owner_party)
    }

    pub(crate) fn money(&self, units: i64) -> Result<Money, Fault> {
        let currency = Currency::parse(&self.currency).map_err(|_| Fault::Damaged)?;
        Ok(Money::new(currency, units))
    }

    pub(crate) fn day_count(&self) -> Result<DayCount, Fault> {
        match self.day_count.as_str() {
            "actual_365" => Ok(DayCount::Actual365),
            "actual_360" => Ok(DayCount::Actual360),
            "actual_actual" => Ok(DayCount::ActualActual),
            _ => Err(Fault::Damaged),
        }
    }

    /// Gross interest and tax of this amount from the opening to a date.
    pub(crate) fn interest(&self, amount: i64, rate: i32, to: Date) -> Result<(i64, i64), Fault> {
        let decimals = self.money(0)?.currency().decimals();
        let from = date(&self.opened_on)?;
        let accrued = fixed_accrual(amount, rate, decimals, self.day_count()?, from, to);
        let due = posting(accrued.ok_or(Fault::Damaged)?, 0, decimals, self.tax_ppm);
        let due = due.map_err(|_| Fault::Damaged)?;
        Ok(due.map_or((0, 0), |d| (d.gross, d.tax)))
    }
}

pub(crate) fn choice_word(choice: SavingsMaturityChoice) -> &'static str {
    match choice {
        SavingsMaturityChoice::PayOut => "pay_out",
        SavingsMaturityChoice::RenewPrincipal => "renew_principal",
        SavingsMaturityChoice::RenewAll => "renew_all",
    }
}

pub(crate) fn state_of(word: &str) -> Result<SavingsDepositState, Fault> {
    Ok(match word {
        "opening" => SavingsDepositState::Opening,
        "open" => SavingsDepositState::Open,
        "failed" => SavingsDepositState::Failed,
        "closing" => SavingsDepositState::Closing,
        "closed" => SavingsDepositState::Closed,
        "matured" => SavingsDepositState::Matured,
        "renewed" => SavingsDepositState::Renewed,
        "paid_out" => SavingsDepositState::PaidOut,
        _ => return Err(Fault::Damaged),
    })
}

pub(crate) fn business(text: &str) -> Result<BusinessDate, Fault> {
    BusinessDate::parse(text).map_err(|_| Fault::Damaged)
}

/// The rate of the band in which the amount falls.
pub(crate) fn rate_for(terms: &ProductTerms, amount: i64) -> Option<i32> {
    let holds = |t: &&crate::Tier| t.from <= amount && t.to.is_none_or(|to| amount < to);
    terms.tiers.iter().find(holds).map(|t| t.rate_ppm)
}

/// A code for the certificate that nobody can guess.
pub(crate) fn verification_code(random: &dyn kit_ids::Random) -> String {
    const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let mut bytes = [0_u8; 16];
    random.fill(&mut bytes);
    let letter = |b: &u8| LETTERS.get(usize::from(b & 31)).copied();
    bytes.iter().filter_map(letter).map(char::from).collect()
}
