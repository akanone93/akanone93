// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings of all modules, as the documents deliver them (`registers/settings`). An
//! institution states its own value in the words of the register: `30 d`, `3 per day`, `off`.
//! Only a setting whose bounds a program can read may be set; for every other one the
//! delivered value stands.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde_json::Value;

/// One register for each module.
const REGISTERS: &[&str] = &[
    include_str!("../../../../registers/settings/accounts.json"),
    include_str!("../../../../registers/settings/agents.json"),
    include_str!("../../../../registers/settings/business.json"),
    include_str!("../../../../registers/settings/cards.json"),
    include_str!("../../../../registers/settings/configuration.json"),
    include_str!("../../../../registers/settings/connectors.json"),
    include_str!("../../../../registers/settings/consent.json"),
    include_str!("../../../../registers/settings/guard.json"),
    include_str!("../../../../registers/settings/identity.json"),
    include_str!("../../../../registers/settings/insights.json"),
    include_str!("../../../../registers/settings/ledger.json"),
    include_str!("../../../../registers/settings/lending.json"),
    include_str!("../../../../registers/settings/marketplace.json"),
    include_str!("../../../../registers/settings/merchants.json"),
    include_str!("../../../../registers/settings/messages.json"),
    include_str!("../../../../registers/settings/migration.json"),
    include_str!("../../../../registers/settings/movement.json"),
    include_str!("../../../../registers/settings/onboarding.json"),
    include_str!("../../../../registers/settings/operations.json"),
    include_str!("../../../../registers/settings/parties.json"),
    include_str!("../../../../registers/settings/payments.json"),
    include_str!("../../../../registers/settings/pin.json"),
    include_str!("../../../../registers/settings/pricing-limits.json"),
    include_str!("../../../../registers/settings/reach.json"),
    include_str!("../../../../registers/settings/reporting.json"),
    include_str!("../../../../registers/settings/risk.json"),
    include_str!("../../../../registers/settings/savings.json"),
    include_str!("../../../../registers/settings/settlement.json"),
    include_str!("../../../../registers/settings/staff.json"),
    include_str!("../../../../registers/settings/support.json"),
    include_str!("../../../../registers/settings/transfers.json"),
    include_str!("../../../../registers/settings/trust.json"),
    include_str!("../../../../registers/settings/wallets.json"),
];

/// The keys that no program reads yet (`CFG-114`).
const IDLE: &str = include_str!("../../../../registers/readers/idle.txt");

/// What a value may be.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Bounds {
    /// One of these words.
    OneOf(Vec<String>),
    /// From one amount to another, in thousandths of the smallest unit.
    Range(Amount, Amount),
    /// A version of an application: dotted numbers.
    Version,
    /// Words for a person. Nothing can be compared with them.
    Unread,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    Plain,
    Millisecond,
    /// A month has no fixed length, so it is only compared with months and years.
    Month,
    Metre,
    Percent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Amount {
    thousandths: i64,
    unit: Unit,
}

/// What is known of a setting.
struct Known {
    /// How many parts the delivered value has, such as two for `10 per hour, 50 per day`.
    parts: usize,
    bounds: Bounds,
    institution: bool,
    product: bool,
}

fn thousandths(text: &str) -> Option<i64> {
    let text = text.replace(',', "");
    let (whole, part) = text.split_once('.').unwrap_or((&text, "0"));
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || !digits(part) || part.len() > 3 {
        return None;
    }
    let part: i64 = format!("{part:0<3}").parse().ok()?;
    whole
        .parse::<i64>()
        .ok()?
        .checked_mul(1000)?
        .checked_add(part)
}

/// A number at the beginning of a text, with its unit; the words after it say what is counted.
fn amount(text: &str, other: Option<&str>) -> Option<Amount> {
    let text = text.trim();
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',');
    let (number, rest) = text.split_at_checked(end.unwrap_or(text.len()))?;
    let own = rest.trim().split(' ').next().unwrap_or_default();
    let word = if own.is_empty() {
        other.unwrap_or_default()
    } else {
        own
    };
    let (unit, times) = match word {
        "ms" => (Unit::Millisecond, 1),
        "s" => (Unit::Millisecond, 1_000),
        "min" | "minutes" | "minute" => (Unit::Millisecond, 60_000),
        "h" | "hours" | "hour" => (Unit::Millisecond, 3_600_000),
        "d" | "days" | "day" => (Unit::Millisecond, 86_400_000),
        "month" | "months" => (Unit::Month, 1),
        "year" | "years" => (Unit::Month, 12),
        "m" => (Unit::Metre, 1),
        "km" => (Unit::Metre, 1_000),
        "%" => (Unit::Percent, 1),
        _ => (Unit::Plain, 1),
    };
    let number = number.trim_end_matches(',');
    Some(Amount {
        thousandths: thousandths(number)?.checked_mul(times)?,
        unit,
    })
}

fn bounds(text: &str) -> Bounds {
    let words: Vec<&str> = text.split('`').collect();
    let named = words.iter().skip(1).step_by(2).map(|w| (*w).to_owned());
    let between = words.iter().step_by(2);
    if words.len() > 2 && between.clone().all(|w| matches!(w.trim(), "" | ",")) {
        return Bounds::OneOf(named.collect());
    }
    if matches!(text, "on, off" | "on or off" | "on/off") {
        return Bounds::OneOf(vec!["on".to_owned(), "off".to_owned()]);
    }
    if text == "a published version" {
        return Bounds::Version;
    }
    let Some((low, high)) = text.split_once('–') else {
        return Bounds::Unread;
    };
    let Some(high) = amount(high, None) else {
        return Bounds::Unread;
    };
    let unit = text.split_once('–').map(|(_, rest)| {
        let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ',');
        rest.trim().split(' ').next().unwrap_or_default()
    });
    match amount(low, unit) {
        Some(low) if low.unit == high.unit && low.thousandths <= high.thousandths => {
            Bounds::Range(low, high)
        }
        _ => Bounds::Unread,
    }
}

/// Three or four numbers with dots between them and nothing else.
fn is_version(value: &str) -> bool {
    let short = |part: &str| (1..=6).contains(&part.len());
    let part = |part: &str| short(part) && part.bytes().all(|byte| byte.is_ascii_digit());
    value.split('.').all(part) && (3..=4).contains(&value.split('.').count())
}

fn texts<'a>(row: &'a Value, name: &str) -> impl Iterator<Item = &'a str> {
    let all = row.get(name).and_then(Value::as_array);
    all.into_iter().flatten().filter_map(Value::as_str)
}

fn read() -> BTreeMap<String, Known> {
    let mut all = BTreeMap::new();
    for register in REGISTERS {
        let register: Value = serde_json::from_str(register).unwrap_or_default();
        let rows = register.get("settings").and_then(Value::as_array);
        for row in rows.into_iter().flatten() {
            let text = |name: &str| row.get(name).and_then(Value::as_str).unwrap_or_default();
            let by = |who: &str| texts(row, "setBy").any(|one| one == who);
            let keys: Vec<&str> = texts(row, "keys").collect();
            let parts = text("default").split(',').count();
            for key in &keys {
                // A row for several settings has one value for each of them, or one for all.
                let own = if keys.len() > 1 && parts == keys.len() {
                    1
                } else {
                    parts
                };
                let known = Known {
                    parts: own,
                    bounds: bounds(text("bounds")),
                    institution: by("Institution"),
                    product: by("Product"),
                };
                all.insert((*key).to_owned(), known);
            }
        }
    }
    all
}

static KNOWN: LazyLock<BTreeMap<String, Known>> = LazyLock::new(read);

/// Whether a module has this setting.
pub(crate) fn known(key: &str) -> bool {
    KNOWN.contains_key(key)
}

/// Every setting.
#[cfg(test)]
fn all() -> impl Iterator<Item = &'static str> {
    KNOWN.keys().map(String::as_str)
}

/// Whether a document of this kind may give a setting this value.
pub(crate) fn may_be(key: &str, kind: &str, value: &str) -> bool {
    let Some(known) = KNOWN.get(key) else {
        return false;
    };
    let level = match kind {
        "institution" => known.institution,
        "products" => known.product,
        _ => false,
    };
    let value = value.trim();
    let within = match &known.bounds {
        Bounds::Unread => false,
        Bounds::Version => is_version(value),
        Bounds::OneOf(words) => words.iter().any(|word| word == value),
        Bounds::Range(low, high) => {
            let mut parts = value.split(',').map(|part| amount(part, None));
            parts.clone().count() == known.parts
                && parts.all(|part| {
                    part.is_some_and(|part| {
                        part.unit == low.unit
                            && (low.thousandths..=high.thousandths).contains(&part.thousandths)
                    })
                })
        }
    };
    level && within
}

/// The keys of a pack and the settings that no program reads: a value for one of them changes
/// nothing.
pub(crate) fn idle() -> impl Iterator<Item = &'static str> {
    IDLE.lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: CFG-021 (a setting of a module keeps the bounds of its register).
    #[test]
    fn a_setting_takes_only_what_its_register_allows() {
        assert_eq!(
            bounds("`stop`, `go`"),
            Bounds::OneOf(vec!["stop".into(), "go".into()])
        );
        assert_eq!(bounds("within the country pack"), Bounds::Unread);
        assert_eq!(bounds("a published version"), Bounds::Version);
        for version in ["2.10.0", "1.0.0.4"] {
            assert!(super::is_version(version), "{version}");
        }
        for other in [
            "",
            "2",
            "2.10",
            "2..1",
            "+2.1.0",
            "2.1.x",
            "1.2.3.4.5",
            "1.2.3000000",
        ] {
            assert!(!super::is_version(other), "{other}");
        }
        assert_eq!(bounds("1 h–30 d"), {
            let (low, high) = (3_600_000_000, 2_592_000_000_000);
            let of = |thousandths| Amount {
                thousandths,
                unit: Unit::Millisecond,
            };
            Bounds::Range(of(low), of(high))
        });
        for (key, kind, value, may) in [
            ("wallet.pendingMax", "institution", "2 d", true),
            ("wallet.pendingMax", "institution", "31 d", false),
            ("wallet.pendingMax", "institution", "2", false),
            ("wallet.pendingMax", "institution", "2 d, 3 d", false),
            ("wallet.pendingMax", "products", "2 d", false),
            ("wallet.maxPerParty", "products", "7", true),
            ("wallet.maxPerParty", "institution", "0", false),
            ("wallet.jointOnDeath", "institution", "block", false),
            ("wallet.unheardOf", "institution", "1", false),
        ] {
            assert_eq!(may_be(key, kind, value), may, "{key} {kind} {value}");
        }
        assert!(all().count() > 500);
    }
}
