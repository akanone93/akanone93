// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The order of values: country pack, institution, product, customer (CFG-020 to 023).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

/// What a value is and what stricter means for it (countries/README §6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// A whole number; a lower level may only lower it.
    Max,
    /// A whole number; a lower level may only raise it.
    Min,
    /// Only the value of the higher level.
    Fixed,
    /// A list to which a lower level may only add.
    MayAdd,
}

/// The settings that are known, with their rule and whether a customer may set them. `<n>`
/// stands for a customer level from 0 to 3.
const KEYS: &[(&str, Rule, bool)] = &[
    ("money.currencies", Rule::Fixed, false),
    ("services.forbidden", Rule::MayAdd, false),
    ("levels.used", Rule::Fixed, false),
    ("languages.list", Rule::MayAdd, false),
    ("limits.level<n>.balanceMax", Rule::Max, true),
    ("limits.level<n>.dayMax", Rule::Max, true),
    ("limits.level<n>.monthMax", Rule::Max, true),
    ("limits.level<n>.paymentMax", Rule::Max, true),
    ("limits.level<n>.p2pDayMax", Rule::Max, true),
    ("limits.level<n>.merchantDayMax", Rule::Max, true),
    ("limits.cashInDayMax", Rule::Max, true),
    ("limits.cashOutDayMax", Rule::Max, true),
    ("limits.billDayMax", Rule::Max, true),
    ("agents.minAge", Rule::Min, false),
    ("agents.cashOutDayMax", Rule::Max, false),
    ("fees.increaseNoticeDays", Rule::Min, false),
    ("complaints.ackHours", Rule::Max, false),
    ("retention.transactions", Rule::Min, false),
    ("data.location", Rule::Fixed, false),
    ("ages.customerMin", Rule::Min, false),
    ("notices.customerChangeDays", Rule::Min, false),
    ("ussd.channelAllowed", Rule::Fixed, false),
];

/// A level below the country pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    /// The country pack.
    Country,
    /// The institution.
    Institution,
    /// A product.
    Product,
}

/// The rule of a key and whether a customer may set it; nothing for an unknown key.
#[must_use]
pub fn rule(key: &str) -> Option<(Rule, bool)> {
    let general: String = match key
        .strip_prefix("limits.level")
        .and_then(|r| r.split_once('.'))
    {
        Some(("0" | "1" | "2" | "3", rest)) => format!("limits.level<n>.{rest}"),
        _ => key.to_owned(),
    };
    KEYS.iter().find(|k| k.0 == general).map(|k| (k.1, k.2))
}

/// One value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setting {
    /// A whole number, money in minor units.
    Number(i64),
    /// Yes or no.
    Flag(bool),
    /// A code.
    Code(String),
    /// A set of codes.
    List(BTreeSet<String>),
}

impl Setting {
    /// Reads a value in the form that fits the rule of its key; nothing outside its range.
    #[must_use]
    pub fn read(rule: Rule, value: &Value) -> Option<Self> {
        let number = |v: &Value| match v {
            Value::String(text) => text.parse().ok(),
            other => other.as_i64(),
        };
        match (rule, value) {
            (Rule::Max | Rule::Min, v) => number(v).filter(|n| *n >= 0).map(Self::Number),
            (Rule::Fixed, Value::Bool(flag)) => Some(Self::Flag(*flag)),
            (Rule::Fixed, Value::String(code)) => Some(Self::Code(code.clone())),
            (Rule::Fixed | Rule::MayAdd, Value::Array(items)) => items
                .iter()
                .map(|i| i.as_str().map(str::to_owned))
                .collect::<Option<_>>()
                .map(Self::List),
            _ => None,
        }
    }

    /// Whether this value is at least as strict as the higher one.
    #[must_use]
    pub fn keeps(&self, rule: Rule, higher: &Self) -> bool {
        match (rule, self, higher) {
            (Rule::Max, Self::Number(low), Self::Number(high)) => low <= high,
            (Rule::Min, Self::Number(low), Self::Number(high)) => low >= high,
            (Rule::Fixed, low, high) => low == high,
            (Rule::MayAdd, Self::List(low), Self::List(high)) => low.is_superset(high),
            _ => false,
        }
    }

    /// The value as text for a refusal or an answer.
    #[must_use]
    pub fn json(&self) -> Value {
        match self {
            Self::Number(n) => Value::from(*n),
            Self::Flag(f) => Value::from(*f),
            Self::Code(c) => Value::from(c.as_str()),
            Self::List(l) => l.iter().cloned().collect::<Vec<_>>().into(),
        }
    }
}

/// A value of a country pack from a date on.
#[derive(Clone, Debug)]
pub struct PackValue {
    /// The value.
    pub value: Setting,
    /// Date from which it applies, `YYYY-MM-DD`; empty where unknown, then it applies.
    pub from: String,
    /// Whether a person has confirmed it, with role and day.
    pub verified: bool,
    /// Title, section and day of reading of the source.
    pub source: (String, String, String),
}

/// The values of one country pack.
#[derive(Clone, Debug)]
pub struct Pack {
    /// The version of the pack.
    pub version: String,
    values: BTreeMap<String, Vec<PackValue>>,
}

impl Pack {
    /// Reads `pack.json`. Every entry has a known key, its direction and a value in range.
    ///
    /// # Errors
    /// The key or member that is wrong.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let file: Value = serde_json::from_slice(bytes).map_err(|_| "pack".to_owned())?;
        let text =
            |v: &Value, name: &str| v.get(name).and_then(Value::as_str).unwrap_or("").to_owned();
        let version = text(&file, "packVersion");
        let groups = file.get("groups").and_then(Value::as_object);
        let groups = groups.filter(|_| !version.is_empty()).ok_or("pack")?;
        let mut values: BTreeMap<String, Vec<PackValue>> = BTreeMap::new();
        for entry in groups.values().filter_map(Value::as_array).flatten() {
            let key = text(entry, "key");
            let (rule, _) = rule(&key).ok_or_else(|| key.clone())?;
            let direction = match rule {
                Rule::Max => "max",
                Rule::Min => "min",
                Rule::Fixed => "fixed",
                Rule::MayAdd => "set",
            };
            let raw = entry.get("value").ok_or_else(|| key.clone())?;
            if raw.as_str() == Some("none") {
                continue;
            }
            let value = Setting::read(rule, raw).filter(|_| text(entry, "direction") == direction);
            let source = entry.get("source").cloned().unwrap_or(Value::Null);
            let verified = text(entry, "verified") != "no"
                && !text(entry, "verifiedBy").is_empty()
                && !text(entry, "verifiedOn").is_empty();
            values.entry(key.clone()).or_default().push(PackValue {
                value: value.ok_or(key)?,
                from: text(entry, "appliesFrom"),
                verified,
                source: (
                    text(&source, "title"),
                    text(&source, "section"),
                    text(entry, "readOn"),
                ),
            });
        }
        Ok(Self { version, values })
    }

    /// The keys whose value of a day nobody has confirmed.
    pub fn unverified(&self, day: &str) -> impl Iterator<Item = &str> {
        let keys = self.values.keys().map(String::as_str);
        keys.filter(move |key| self.on(key, day).is_some_and(|v| !v.verified))
    }

    /// The value that applies on a day.
    #[must_use]
    pub fn on(&self, key: &str, day: &str) -> Option<&PackValue> {
        let applies = self
            .values
            .get(key)?
            .iter()
            .filter(|v| v.from.as_str() <= day);
        applies.max_by(|a, b| a.from.cmp(&b.from))
    }
}

/// The value that counts and where it comes from.
#[derive(Clone, Debug)]
pub struct Effective {
    /// The value.
    pub value: Setting,
    /// The level that decided.
    pub origin: Level,
    /// The value of each level that has one.
    pub bounds: Vec<(Level, Setting)>,
    /// Levels whose value is not allowed any more; the stricter one applies (CFG-023).
    pub not_allowed: Vec<Level>,
}

/// Resolves a key from the values of the levels, highest first. A value of a lower level
/// counts only where it is at least as strict.
#[must_use]
pub fn resolve(
    rule: Rule,
    levels: impl IntoIterator<Item = (Level, Setting)>,
) -> Option<Effective> {
    let mut levels = levels.into_iter();
    let (origin, value) = levels.next()?;
    let mut found = Effective {
        bounds: vec![(origin, value.clone())],
        value,
        origin,
        not_allowed: Vec::new(),
    };
    for (level, value) in levels {
        found.bounds.push((level, value.clone()));
        if !value.keeps(rule, &found.value) {
            found.not_allowed.push(level);
        } else if value != found.value {
            found.value = value;
            found.origin = level;
        }
    }
    Some(found)
}
