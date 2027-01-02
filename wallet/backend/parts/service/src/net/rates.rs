// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The public rates of the institution.

use cards::ports::MidRate;
use kit_contract::Value;
use kit_ids::Instant;
use kit_money::{Currency, Rate};
use kit_program::ask::NotDone;
use serde_json::json;

use super::{GET_RATES, Net, text, unread};

fn rate(line: &Value) -> Option<MidRate> {
    let currency = |key| Currency::parse(&text(line, key)?).ok();
    let ends = Instant::parse(&text(line, "validUntil")?).ok()?;
    let rate = Rate::parse(
        currency("base")?,
        currency("quote")?,
        &text(line, "mid")?,
        ends,
    );
    Some(MidRate(rate.ok()?))
}

impl Net {
    /// Every mid rate that can be used now, as `pricing-limits` publishes it.
    pub(crate) async fn mid_rates(&self) -> Result<Vec<MidRate>, NotDone> {
        let answer = self.read(GET_RATES, json!({})).await?;
        let lines = match answer.get("rates") {
            None => return Ok(Vec::new()),
            Some(lines) => lines.as_array().ok_or_else(unread)?,
        };
        let rates = lines.iter().map(rate).collect::<Option<_>>();
        rates.ok_or_else(unread)
    }
}
