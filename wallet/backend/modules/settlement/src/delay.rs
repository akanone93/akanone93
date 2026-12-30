// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The dates of settlement. With the timing `delayed` (settlement.md 2.1) a batch holds only
//! what was posted before the end of the business day that lies `delay_days` business days
//! back. A refused payout at once names the next date of the schedule (`STL-028`).

use kit_ids::Instant;

use crate::fault::{Fault, down};
use crate::module::SettlementModule;
use crate::ports::Outside;

/// No business day is shorter than this, so that so many business days back are at least so
/// many times this back. The database has the same rule.
const SHORTEST_DAY_MILLIS: i64 = 23 * 3_600_000;

impl<O: Outside> SettlementModule<O> {
    /// The bound of a cut-off now, or `None` without a delay. No usable answer about the
    /// business days means no cut-off.
    pub(crate) async fn bound(
        &self,
        currency: &str,
        delay_days: i32,
    ) -> Result<Option<Instant>, Fault> {
        let days = u32::try_from(delay_days).map_err(|_| Fault::Damaged("agreement"))?;
        if days == 0 {
            return Ok(None);
        }
        let at = self.outside.business_day_end(currency, days).await;
        let at = at.ok_or_else(down)?;
        let least = i64::from(days.saturating_sub(1)).saturating_mul(SHORTEST_DAY_MILLIS);
        if at.unix_millis() > self.clock.now().unix_millis().saturating_sub(least) {
            return Err(down());
        }
        Ok(Some(at))
    }

    /// The next date of a schedule; one that has passed is no answer.
    pub(crate) async fn date_of(&self, schedule: &str) -> Result<Instant, Fault> {
        let at = self.outside.next_payout(schedule).await;
        let at = at.filter(|at| *at > self.clock.now());
        at.ok_or_else(down)
    }
}
