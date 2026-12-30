// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a country pack and the documents of a snapshot say, as `pricing-limits` reads it.

use configuration::checks::{self, Documents};
use configuration::pack::Pack;
use configuration::values::Setting;
use kit_money::Currency;
use pricing_limits::{CountryValues, Stated};
use serde_json::Value;

pub(crate) struct Values<'a> {
    pub(crate) pack: &'a Pack,
    pub(crate) documents: &'a Documents,
    /// The open products, each of whose values may be stricter.
    pub(crate) products: &'a [String],
    pub(crate) day: &'a str,
    pub(crate) currency: Currency,
}

impl Values<'_> {
    /// Whether the pack, the institution or an open product says anything of this setting.
    pub(crate) fn states(&self, key: &str) -> bool {
        let mut places =
            std::iter::once(None).chain(self.products.iter().map(|code| Some(code.as_str())));
        self.pack.on(key, self.day).is_some()
            || places.any(|place| {
                checks::effective(key, place, self.day, self.pack, self.documents).is_some()
            })
    }
}

fn stated_in(unit: &str) -> Option<Currency> {
    Currency::parse(unit.strip_prefix("minor:")?).ok()
}

impl CountryValues for Values<'_> {
    /// The lowest value of the pack, the institution and every open product.
    fn largest(&self, key: &str) -> Stated {
        let products = self.products.iter().map(|code| Some(code.as_str()));
        let found = std::iter::once(None)
            .chain(products)
            .filter_map(|product| {
                let found = checks::effective(key, product, self.day, self.pack, self.documents)?;
                match found.value {
                    Setting::Number(units) => Some(units),
                    _ => None,
                }
            })
            .min();
        let of_pack = self.pack.on(key, self.day);
        let currency = match of_pack {
            Some(value) => stated_in(&value.unit),
            None => Some(self.currency),
        };
        match (found, currency) {
            (Some(units), Some(currency)) => Stated::Units(units, currency),
            // A unit that names no currency cannot be read.
            (Some(_), None) => Stated::Units(-1, self.currency),
            (None, _) if of_pack.is_none() && self.pack.unlimited(key) => Stated::Unlimited,
            (None, _) => Stated::Absent,
        }
    }

    fn value(&self, key: &str) -> Option<(Value, Option<Currency>)> {
        let Some(found) = self.pack.on(key, self.day) else {
            let none = Value::String("none".to_owned());
            return self.pack.unlimited(key).then_some((none, None));
        };
        let read = |text: &String| {
            let parsed = serde_json::from_str::<Value>(text).ok();
            parsed
                .filter(Value::is_object)
                .unwrap_or_else(|| Value::String(text.clone()))
        };
        let value = match &found.value {
            Setting::Number(number) => Value::from(*number),
            Setting::Flag(flag) => Value::from(*flag),
            Setting::Code(code) => Value::from(code.clone()),
            Setting::List(all) => Value::Array(all.iter().map(read).collect()),
            Setting::Table(text) => serde_json::from_str(text).ok()?,
        };
        Some((value, stated_in(&found.unit)))
    }
}
