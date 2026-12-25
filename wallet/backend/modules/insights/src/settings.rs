// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings of insights.md §9 that the built operations use.

use kit_money::Currency;

use crate::CategoryRules;

/// The settings, at their defaults from [`Settings::new`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// `insight.eraseWithin`, in seconds: 1 to 24 hours.
    pub erase_within_seconds: u32,
    /// `insight.maxBudgets`: 1 to 50.
    pub max_budgets: u32,
    /// Minutes by which the time of the institution is ahead of UTC, for days and months.
    pub utc_offset_minutes: i32,
    /// Entries read in one step of a calculation: 1 to 100.
    pub page_size: u32,
    /// The currency of the example figures shown without consent.
    pub currency: Currency,
    /// `insight.categoryRules`, which count once their test set has passed.
    pub rules: CategoryRules,
}

impl Settings {
    /// The defaults of the document, with the currency of the institution.
    #[must_use]
    pub fn new(currency: Currency) -> Self {
        Self {
            erase_within_seconds: 86_400,
            max_budgets: 20,
            utc_offset_minutes: 0,
            page_size: 100,
            currency,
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
        if !(1..=50).contains(&self.max_budgets) {
            return Err("insight.maxBudgets");
        }
        if !(-1_440..=1_440).contains(&self.utc_offset_minutes) {
            return Err("utc offset");
        }
        if !(1..=100).contains(&self.page_size) {
            return Err("page size");
        }
        // The empty default stands for no rules yet: nothing is calculated with it.
        if self.rules != CategoryRules::default() && !self.rules.valid() {
            return Err("insight.categoryRules");
        }
        Ok(())
    }
}
