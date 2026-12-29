// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings of insights.md §9 that the built operations use.

use core::time::Duration;

use kit_money::{Currency, Money};

use crate::{CategoryRules, TipRules};

/// The most rows of sums that one answer is made from; more are never cut off but refused.
pub(crate) const SUM_ROWS: u32 = 100_000;
/// The most rows of one export; more are refused.
pub(crate) const EXPORT_ROWS: u32 = 500_000;

/// The settings, at their defaults from [`Settings::new`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// `insight.eraseWithin`, in seconds: 1 to 24 hours.
    pub erase_within_seconds: u32,
    /// `insight.syncInterval`, in seconds: 1 minute to 24 hours.
    pub sync_interval_seconds: u32,
    /// `insight.maxBudgets`: 1 to 50.
    pub max_budgets: u32,
    /// Minutes by which the time of the institution is ahead of UTC, for days and months.
    pub utc_offset_minutes: i32,
    /// `insight.intervalTolerance`, in days: 1 to 7.
    pub interval_tolerance_days: u32,
    /// `insight.amountTolerance`, in percent: 1 to 50.
    pub amount_tolerance_percent: u32,
    /// `insight.priceRise`, in percent: 0 to 20.
    pub price_rise_percent: u32,
    /// `insight.lowBalance`, one amount for each currency; zero where none is given.
    pub low_balance: Vec<Money>,
    /// `insight.forecastAlert`, in percent of the balance: 5 to 100.
    pub forecast_alert_percent: u32,
    /// `insight.scorePerMonth`: 0 to 12.
    pub score_per_month: u32,
    /// `insight.tipRules`; without rules no tip is offered.
    pub tip_rules: TipRules,
    /// How long another part is waited for, at most 30 seconds.
    pub answer_within: Duration,
    /// Entries read in one step of a calculation: 1 to 100.
    pub page_size: u32,
    /// The currency of the example figures shown without consent.
    pub currency: Currency,
    /// Rows of sums that are read at most: 1 to 100,000.
    pub sum_rows: u32,
    /// Rows of an export at most: 1 to 500,000.
    pub export_rows: u32,
    /// `insight.categoryRules`, which count once their test set has passed.
    pub rules: CategoryRules,
}

impl Settings {
    /// The defaults of the document, with the currency of the institution.
    #[must_use]
    pub fn new(currency: Currency) -> Self {
        Self {
            erase_within_seconds: 86_400,
            sync_interval_seconds: 900,
            max_budgets: 20,
            utc_offset_minutes: 0,
            page_size: 100,
            interval_tolerance_days: 3,
            amount_tolerance_percent: 15,
            price_rise_percent: 2,
            low_balance: Vec::new(),
            forecast_alert_percent: 20,
            answer_within: Duration::from_secs(5),
            score_per_month: 1,
            tip_rules: TipRules::default(),
            currency,
            sum_rows: SUM_ROWS,
            export_rows: EXPORT_ROWS,
            rules: CategoryRules::default(),
        }
    }

    /// Checks the bounds of §9.
    ///
    /// # Errors
    /// The key of the first setting that is out of its bounds.
    pub fn check(&self) -> Result<(), &'static str> {
        if !(3_600..=86_400).contains(&self.erase_within_seconds) {
            return Err("insight.eraseWithin");
        }
        if !(60..=86_400).contains(&self.sync_interval_seconds) {
            return Err("insight.syncInterval");
        }
        if !(1..=50).contains(&self.max_budgets) {
            return Err("insight.maxBudgets");
        }
        if !(-1_440..=1_440).contains(&self.utc_offset_minutes) {
            return Err("utc offset");
        }
        if !(1..=100).contains(&self.page_size) {
            return Err("page size");
        }
        self.check_forecast()?;
        if self.score_per_month > 12 {
            return Err("insight.scorePerMonth");
        }
        if !self.tip_rules.valid() {
            return Err("insight.tipRules");
        }
        if !(1..=SUM_ROWS).contains(&self.sum_rows) {
            return Err("sum rows");
        }
        if !(1..=EXPORT_ROWS).contains(&self.export_rows) {
            return Err("export rows");
        }
        // The empty default stands for no rules yet: nothing is calculated with it.
        if self.rules != CategoryRules::default() && !self.rules.valid() {
            return Err("insight.categoryRules");
        }
        Ok(())
    }

    fn check_forecast(&self) -> Result<(), &'static str> {
        if !(1..=7).contains(&self.interval_tolerance_days) {
            return Err("insight.intervalTolerance");
        }
        if !(1..=50).contains(&self.amount_tolerance_percent) {
            return Err("insight.amountTolerance");
        }
        if self.price_rise_percent > 20 {
            return Err("insight.priceRise");
        }
        if self.low_balance.iter().any(|low| low.minor_units() < 0) {
            return Err("insight.lowBalance");
        }
        if !(5..=100).contains(&self.forecast_alert_percent) {
            return Err("insight.forecastAlert");
        }
        if self.answer_within.is_zero() || self.answer_within > Duration::from_secs(30) {
            return Err("answer within");
        }
        Ok(())
    }
}
