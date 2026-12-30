// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Terms of savings products (`savings.terms`, `SAV-020`).

use jiff::civil::Date;
use kit_money::{Currency, Money};

/// How the days of a year are counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DayCount {
    /// Every year has 365 days.
    Actual365,
    /// Every year has 360 days.
    Actual360,
    /// The days of the year of the date.
    ActualActual,
}

/// One band of the balance with its yearly rate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tier {
    /// Its name.
    pub code: String,
    /// The first minor unit of the band.
    pub from: i64,
    /// The end of the band, excluded; none for the last one.
    pub to: Option<i64>,
    /// Yearly rate in parts per million.
    pub rate_ppm: i32,
}

/// The protection of a product by the country pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Protection {
    /// Code of the text that is shown.
    pub text_code: String,
    /// The protected limit; none where there is no protection.
    pub limit: Option<Money>,
}

/// One version of the terms of a product.
#[derive(Clone, Debug)]
pub struct ProductTerms {
    /// Product code.
    pub product: String,
    /// Version, rising.
    pub version: u32,
    /// First day on which it holds.
    pub from: Date,
    /// First day on which it is no longer offered.
    pub until: Option<Date>,
    /// Currency.
    pub currency: Currency,
    /// Day count.
    pub day_count: DayCount,
    /// Bands of the balance, from zero without gap or overlap.
    pub tiers: Vec<Tier>,
    /// Tax kept back from interest, in parts per million.
    pub tax_ppm: i32,
    /// A product of the Islamic type earns and shows no interest (`SAV-026`).
    pub islamic: bool,
    /// Smallest amount of a deposit.
    pub minimum: i64,
    /// Largest amount of a deposit.
    pub maximum: i64,
    /// Offered terms of a deposit in days.
    pub term_days: Vec<u32>,
    /// Yearly rate that an early closing earns.
    pub early_rate_ppm: i32,
    /// Whether a part may be taken out early.
    pub partial_allowed: bool,
    /// Protection text and limit.
    pub protection: Option<Protection>,
}

impl ProductTerms {
    /// Whether the terms may be used: tiers without gap or overlap from zero, and rates and
    /// tax between nothing and the whole.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        let part = |ppm: i32| (0..=1_000_000).contains(&ppm);
        let mut next = Some(0);
        for tier in &self.tiers {
            let joins = next == Some(tier.from) && tier.to.is_none_or(|to| to > tier.from);
            if !joins || !part(tier.rate_ppm) {
                return false;
            }
            next = tier.to;
        }
        let amounts = self.minimum > 0 && self.maximum >= self.minimum;
        !self.tiers.is_empty()
            && next.is_none()
            && part(self.tax_ppm)
            && part(self.early_rate_ppm)
            && amounts
    }
}
