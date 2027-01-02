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

/// The mid rate of exactly this pair with the instant of the list. The pair the other way
/// round is not turned over.
fn pair(
    answer: &Value,
    base: Currency,
    quote: Currency,
) -> Result<Option<(Rate, Instant)>, NotDone> {
    let lines = match answer.get("rates") {
        None => return Ok(None),
        Some(lines) => lines.as_array().ok_or_else(unread)?,
    };
    for line in lines {
        let MidRate(found) = rate(line).ok_or_else(unread)?;
        if found.base() == base && found.quote() == quote {
            let at = text(answer, "asOf").and_then(|at| Instant::parse(&at).ok());
            return Ok(Some((found, at.ok_or_else(unread)?)));
        }
    }
    Ok(None)
}

impl Net {
    /// The mid rate of a pair and its time; nothing where `pricing-limits` publishes none.
    pub(crate) async fn mid_rate(
        &self,
        base: Currency,
        quote: Currency,
    ) -> Result<Option<(Rate, Instant)>, NotDone> {
        let answer = self.read(GET_RATES, json!({})).await?;
        pair(&answer, base, quote)
    }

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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    // Verifies: ARC-105, ACC-009.
    #[test]
    fn a_rate_is_that_of_the_pair_asked_for() {
        let of = |code| Currency::parse(code).unwrap();
        let (usd, etb) = (of("USD"), of("ETB"));
        let line = json!({"base": "USD", "quote": "ETB", "mid": "57.5",
            "validUntil": "2027-01-02T12:00:00.000Z"});
        let answer = json!({"rates": [line.clone()], "asOf": "2027-01-02T11:00:00.000Z"});
        let found = pair(&answer, usd, etb).unwrap().unwrap();
        assert_eq!((found.0.base(), found.0.quote()), (usd, etb));
        assert_eq!(found.1, Instant::parse("2027-01-02T11:00:00.000Z").unwrap());
        // Another pair, also the same one turned over, is not there.
        assert!(matches!(pair(&answer, etb, usd), Ok(None)));
        assert!(matches!(pair(&json!({}), usd, etb), Ok(None)));
        for unreadable in [
            json!({"rates": "none"}),
            json!({"rates": [{"base": "USD"}]}),
            json!({"rates": [line]}),
        ] {
            assert!(pair(&unreadable, usd, etb).is_err());
        }
    }
}
