// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Both currencies during the period of a replacement (WAL-092): every amount can be shown in
//! both, and only the one in force can be paid.

use kit_db::Tx;
use kit_errors::GeneralError;
use kit_ids::BusinessDate;
use kit_money::{Currency, Money};

use crate::queries::{BothCurrencies, FixPeriod};
use crate::{Fault, Wallets};

/// An amount with what it is in the other currency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BothAmounts {
    /// The amount in the currency in force; only this one can be paid.
    pub in_force: Money,
    /// The same in the other currency, for showing only; absent outside the period.
    pub other: Option<Money>,
}

impl Wallets {
    /// Fixes the days, both included, that the pack names for showing both currencies.
    ///
    /// # Errors
    /// `ChangedMeanwhile` for other days than before or a currency that is not replaced.
    pub async fn fix_both_period(
        &self,
        tx: &mut Tx<'_>,
        from: Currency,
        starts: BusinessDate,
        ends: BusinessDate,
    ) -> Result<(), Fault> {
        if ends.to_string() < starts.to_string() {
            return Err(Fault::invalid("period"));
        }
        let (starts, ends) = (starts.to_string(), ends.to_string());
        let params = (from.code(), starts.as_str(), ends.as_str());
        match tx.optional::<FixPeriod>(params).await? {
            Some((word,)) if word == "done" || word == "same" => Ok(()),
            _ => Err(Fault::General(GeneralError::ChangedMeanwhile)),
        }
    }

    /// The amount of a balance, quote or receipt of the day `day` in both currencies. An
    /// amount of either currency is accepted; the one in force comes first.
    ///
    /// # Errors
    /// The database.
    pub async fn in_both(
        &self,
        tx: &mut Tx<'_>,
        amount: Money,
        day: BusinessDate,
    ) -> Result<BothAmounts, Fault> {
        let day = day.to_string();
        let own = amount.currency();
        let params = (own.code(), amount.minor_units(), day.as_str());
        let found = tx.optional::<BothCurrencies>(params).await?;
        let Some((from, to, replaced, units)) = found else {
            return Ok(BothAmounts {
                in_force: amount,
                other: None,
            });
        };
        let other = if from == own.code() { &to } else { &from };
        let other = Currency::parse(other).map_err(|_| Fault::Damaged("currency"))?;
        let other = Money::new(other, units);
        let current = if replaced { &to } else { &from };
        let (in_force, other) = if current == own.code() {
            (amount, other)
        } else {
            (other, amount)
        };
        Ok(BothAmounts {
            in_force,
            other: Some(other),
        })
    }
}
