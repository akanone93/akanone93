// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Values of the world that several tests share. The crash test reads this file too.

use std::sync::Arc;

use kit_ids::Instant;
use kit_money::{Currency, Ppm};
use movement::ExchangeRules;
use pricing_limits as pricing;

use crate::world::etb;

pub(crate) const PARTNER: &str = "ptn_01jv000000e00800000000000p";

pub(crate) fn usd() -> Currency {
    Currency::parse("USD").unwrap()
}

fn pcode(text: &str) -> pricing::Code {
    pricing::Code::parse(text).unwrap()
}

/// A margin of one per cent from the home currency.
pub(crate) fn terms() -> ExchangeRules {
    let set = pricing::MarginSet {
        code: pcode("margins"),
        version: 1,
        effective_from: Instant::from_unix_millis(0).unwrap(),
        rules: vec![pricing::MarginRule {
            code: pcode("home"),
            from: etb(),
            to: usd(),
            when: pricing::Condition::always(),
            margin: Ppm::new(10_000).unwrap(),
        }],
    };
    let allowed = [pricing::Allowed {
        movement_type: pcode("fx_conversion"),
        currency: etb(),
        received_currency: Some(usd()),
        channels: std::collections::BTreeSet::default(),
        roles: std::collections::BTreeSet::default(),
        levels: std::collections::BTreeSet::default(),
        amounts: (1, 1_000_000_000),
    }];
    ExchangeRules {
        margins: Arc::new(pricing::CheckedMargins::check(set, &allowed).unwrap()),
        rate_max_age_ms: 3_600_000,
    }
}
