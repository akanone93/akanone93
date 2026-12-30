// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Limits and fee ceilings as a part takes them (CFG-020 to 023, 047, 066): from the pack and
//! the released documents that the part has checked itself, typed, with currency and exponent.
//! Nothing is filled in: what is not there, not known or not in agreement is refused.

use kit_money::{Currency, Money};
use serde_json::{Map, Value};

use crate::checks::{self, Documents};
use crate::reader::Reader;
use crate::values::{Level, Pack, Rule, Setting, rule};

/// The money value that a part asks for.
#[derive(Clone, Copy, Debug)]
pub struct Wanted<'a> {
    /// The key, as `limits.level1.dayMax`.
    pub key: &'a str,
    /// The product, where the value is that of one.
    pub product: Option<&'a str>,
    /// The currency of the amounts in the hands of the part.
    pub currency: Currency,
}

/// A released amount.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bound {
    /// The amount in minor units of its currency.
    pub amount: Money,
    /// The decimals of the minor unit, as the pack and the currency table both state them.
    pub exponent: u8,
    /// The level that decided.
    pub origin: Level,
    /// The snapshot it comes from.
    pub snapshot: i64,
}

/// The highest fee of a movement type, as the pack states it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ceiling {
    /// One ceiling for every amount.
    Flat(Money),
    /// One ceiling up to an amount and another above it.
    Stepped {
        /// The last amount of the first step.
        up_to: Money,
        /// The ceiling up to it.
        fee: Money,
        /// The ceiling above it.
        above: Money,
    },
}

/// Why no value is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Unreleased {
    /// The program holds no snapshot that it knows to be the newest.
    #[error("the settings are not known to be current")]
    NotReady,
    /// No schema has this key, or its value is no amount.
    #[error("the key names no amount")]
    Unknown,
    /// A value that the answer needs is not there.
    #[error("a value is missing")]
    Missing,
    /// The currency is not that of the value.
    #[error("the value is in another currency")]
    Currency,
    /// The pack or the documents are of another country.
    #[error("the value is of another country")]
    Country,
    /// A value cannot be read, or two of them disagree.
    #[error("the values contradict each other")]
    Contradiction,
}

/// The amounts of the pack are stated in `minor:XXX`.
fn stated_in(unit: &str, currency: Currency) -> Result<(), Unreleased> {
    match unit.strip_prefix("minor:") {
        Some(code) if code == currency.code() => Ok(()),
        _ => Err(Unreleased::Currency),
    }
}

/// The pack uses the currency and counts its minor units as the table of this release does.
fn exponent(pack: &Pack, day: &str, currency: Currency) -> Result<u8, Unreleased> {
    let value = |key| {
        pack.on(key, day)
            .map(|v| &v.value)
            .ok_or(Unreleased::Missing)
    };
    let Setting::List(used) = value("money.currencies")? else {
        return Err(Unreleased::Contradiction);
    };
    if !used.contains(currency.code()) {
        return Err(Unreleased::Currency);
    }
    let Setting::Table(table) = value("money.decimals")? else {
        return Err(Unreleased::Contradiction);
    };
    let table: Value = serde_json::from_str(table).map_err(|_| Unreleased::Contradiction)?;
    let stated = table.get(currency.code()).and_then(Value::as_u64);
    let stated = stated.ok_or(Unreleased::Missing)?;
    if stated != u64::from(currency.decimals()) {
        return Err(Unreleased::Contradiction);
    }
    Ok(currency.decimals())
}

/// A key of a level names one that the pack uses and the product, if it lists some, too.
fn level_used(
    pack: &Pack,
    day: &str,
    key: &str,
    product: Option<&Value>,
) -> Result<(), Unreleased> {
    let level = key
        .strip_prefix("limits.level")
        .and_then(|r| r.split_once('.'));
    let Some((number, _)) = level else {
        return Ok(());
    };
    let name = format!("level{number}");
    let used = pack.on("levels.used", day).ok_or(Unreleased::Missing)?;
    let in_pack = matches!(&used.value, Setting::List(all) if all.contains(&name));
    let listed = product
        .and_then(|p| p.get("levels"))
        .and_then(Value::as_array);
    let in_product = listed.is_none_or(|l| l.iter().any(|v| v.as_str() == Some(&name)));
    if in_pack && in_product {
        Ok(())
    } else {
        Err(Unreleased::Missing)
    }
}

/// A value that a document states and nobody can read is not passed over.
fn readable(document: &Value, key: &str, of: Rule) -> Result<(), Unreleased> {
    match document.get("values").and_then(|v| v.get(key)) {
        Some(value) if Setting::read(of, value).is_none() => Err(Unreleased::Contradiction),
        _ => Ok(()),
    }
}

/// The documents of the institution and of the product that is asked for.
fn documents<'a>(
    all: &'a Documents,
    wanted: Wanted<'_>,
) -> Result<(&'a Value, Option<&'a Value>), Unreleased> {
    let mut institutions = all.iter().filter(|((kind, _), _)| kind == "institution");
    let institution = institutions.next().ok_or(Unreleased::Missing)?.1;
    if institutions.next().is_some() {
        return Err(Unreleased::Contradiction);
    }
    let Some(code) = wanted.product else {
        return Ok((institution, None));
    };
    let product = all.get(&("products".to_owned(), code.to_owned()));
    let product = product.ok_or(Unreleased::Missing)?;
    let currency = product.get("currency").and_then(Value::as_str);
    if currency.ok_or(Unreleased::Missing)? != wanted.currency.code() {
        return Err(Unreleased::Currency);
    }
    Ok((institution, Some(product)))
}

fn amount(value: &Value, currency: Currency) -> Result<Money, Unreleased> {
    match Setting::read(Rule::Max, value) {
        Some(Setting::Number(n)) => Ok(Money::new(currency, n)),
        _ => Err(Unreleased::Contradiction),
    }
}

fn stepped(of: &Map<String, Value>, currency: Currency) -> Result<Ceiling, Unreleased> {
    let member = |name| {
        let value = of.get(name).ok_or(Unreleased::Missing)?;
        amount(value, currency)
    };
    if of.len() != 3 {
        return Err(Unreleased::Contradiction);
    }
    Ok(Ceiling::Stepped {
        up_to: member("upTo")?,
        fee: member("fee")?,
        above: member("above")?,
    })
}

impl Reader {
    /// The day and the pack, where the program knows that it holds the newest snapshot and
    /// that its pack is that of the country of the institution.
    fn current(&self) -> Result<(String, &Pack), Unreleased> {
        if !self.ready() {
            return Err(Unreleased::NotReady);
        }
        let pack = self.pack();
        match self.country() {
            None => Err(Unreleased::Missing),
            Some(country) if country != pack.country => Err(Unreleased::Country),
            Some(_) => Ok((self.today(), pack)),
        }
    }

    /// The limit that counts, by country, institution, product and the level in the key.
    ///
    /// # Errors
    /// [`Unreleased`]; no default takes the place of a value.
    pub fn limit(&self, wanted: Wanted<'_>) -> Result<Bound, Unreleased> {
        let (day, pack) = self.current()?;
        let found = rule(wanted.key).map(|(rule, _)| rule);
        let Some(of @ (Rule::Max | Rule::Min)) = found else {
            return Err(Unreleased::Unknown);
        };
        let snapshot = self.snapshot();
        let (institution, product) = documents(&snapshot.documents, wanted)?;
        level_used(pack, &day, wanted.key, product)?;
        let country = pack.on(wanted.key, &day).ok_or(Unreleased::Missing)?;
        stated_in(&country.unit, wanted.currency)?;
        let exponent = exponent(pack, &day, wanted.currency)?;
        readable(institution, wanted.key, of)?;
        if let Some(product) = product {
            readable(product, wanted.key, of)?;
        }
        let all = &snapshot.documents;
        let effective = checks::effective(wanted.key, wanted.product, &day, pack, all)
            .ok_or(Unreleased::Missing)?;
        let Setting::Number(units) = effective.value else {
            return Err(Unreleased::Unknown);
        };
        Ok(Bound {
            amount: Money::new(wanted.currency, units),
            exponent,
            origin: effective.origin,
            snapshot: snapshot.number,
        })
    }

    /// The highest fee that the country allows for a movement type.
    ///
    /// # Errors
    /// [`Unreleased`]; a type that the table does not name has no ceiling to give.
    pub fn fee_ceiling(
        &self,
        movement_type: &str,
        currency: Currency,
    ) -> Result<Ceiling, Unreleased> {
        let (day, pack) = self.current()?;
        let found = pack.on("fees.max", &day).ok_or(Unreleased::Missing)?;
        stated_in(&found.unit, currency)?;
        exponent(pack, &day, currency)?;
        let Setting::Table(table) = &found.value else {
            return Err(Unreleased::Contradiction);
        };
        let table: Value = serde_json::from_str(table).map_err(|_| Unreleased::Contradiction)?;
        match table.get(movement_type).ok_or(Unreleased::Missing)? {
            Value::Object(steps) => stepped(steps, currency),
            flat => amount(flat, currency).map(Ceiling::Flat),
        }
    }
}
