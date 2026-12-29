// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The values of a place, made from a country pack. A pack that cannot be read gives no rules.

use std::collections::BTreeSet;

use kit_money::{Currency, Money, Ppm};
use serde_json::Value;

use crate::condition::Condition;
use crate::counted::{Counted, KINDS};
use crate::limit::{Effect, Group, Limit, LimitHours, Measure, Owner, Scope, Side};
use crate::place::{FeeMaximum, PlaceMark, PlaceRules, Tax, TaxBase, TaxPayer, TaxValue};
use crate::{Code, CodeField, DayWindow, LocalZone, NumberField, Payer, Period};

/// The account of the taxes in the ledger.
const TAX_ACCOUNT: &str = "2500";

/// What a pack says of the largest value of a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stated {
    /// The pack says `none`.
    Unlimited,
    /// A value in smallest units.
    Units(i64, Currency),
    /// The pack has no such key: nothing is allowed.
    Absent,
}

/// The values of a pack, as whoever read and checked it gives them.
pub trait CountryValues {
    /// The largest amount of a key, after the stricter levels of the institution.
    fn largest(&self, key: &str) -> Stated;
    /// Any other value, with the currency of its unit; the text `none` where the pack says so.
    fn value(&self, key: &str) -> Option<(Value, Option<Currency>)>;
}

/// The key or form that could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the pack cannot be read at {0}")]
pub struct Unread(pub String);

type Read<T> = Result<T, Unread>;

fn unread(at: &str) -> Unread {
    Unread(at.to_owned())
}

fn code(text: &str) -> Read<Code> {
    Code::parse(text).map_err(|_| unread(text))
}

fn need(pack: &dyn CountryValues, key: &str) -> Read<(Value, Option<Currency>)> {
    pack.value(key).ok_or_else(|| unread(key))
}

/// The entries of a list; `none` has no entry.
fn entries(pack: &dyn CountryValues, key: &str) -> Read<Vec<Value>> {
    match need(pack, key)?.0 {
        Value::Array(all) => Ok(all),
        Value::String(word) if word == "none" => Ok(Vec::new()),
        _ => Err(unread(key)),
    }
}

fn whole(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
        .filter(|number| *number >= 0)
}

fn number<T: TryFrom<i64>>(pack: &dyn CountryValues, key: &str) -> Read<T> {
    let (value, _) = need(pack, key)?;
    whole(&value)
        .and_then(|number| T::try_from(number).ok())
        .ok_or_else(|| unread(key))
}

fn word<'a>(object: &'a Value, name: &str) -> Read<&'a str> {
    let found = object.get(name).and_then(Value::as_str);
    found.ok_or_else(|| unread(name))
}

/// A rate in percent with at most four decimals.
fn percent(text: &str) -> Option<Ppm> {
    let (units, decimals) = text.split_once('.').unwrap_or((text, ""));
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    if units.is_empty() || decimals.len() > 4 || !digits(units) || !digits(decimals) {
        return None;
    }
    let parts: i64 = format!("{decimals:0<4}").parse().ok()?;
    let parts = units
        .parse::<i64>()
        .ok()?
        .checked_mul(10_000)?
        .checked_add(parts)?;
    Ppm::new(parts.try_into().ok()?).ok()
}

fn due(on_purchases: bool) -> Read<Condition> {
    if !on_purchases {
        return Ok(Condition::always());
    }
    let types = group("purchases", Some(Counted::Merchant))?.movement_types;
    Ok(Condition::Is(
        CodeField::MovementType,
        types.unwrap_or_default(),
    ))
}

fn tax(entry: &Value) -> Read<Tax> {
    let at = "taxes.list";
    let members = entry.as_object().ok_or_else(|| unread(at))?;
    let known = ["name", "base", "rate", "payer", "place"];
    if members.keys().any(|name| !known.contains(&name.as_str())) {
        return Err(unread(at));
    }
    let base = match word(entry, "base")? {
        "fee" => TaxBase::Fee,
        // A net price is the price of goods: the tax is due on purchases from a merchant alone.
        "amount" | "net_price" => TaxBase::Amount,
        _ => return Err(unread(at)),
    };
    let payer = match word(entry, "payer")? {
        "fee_payer" => TaxPayer::PayerOfFee,
        "buyer" => TaxPayer::Party(Payer::Source),
        "seller" => TaxPayer::Party(Payer::Receiver),
        "institution" => TaxPayer::Party(Payer::Institution),
        _ => return Err(unread(at)),
    };
    let place = match entry.get("place").map(|place| place.as_str()) {
        None | Some(Some("home")) => PlaceMark::Home,
        Some(Some("customer")) => PlaceMark::Customer,
        Some(Some("outlet")) => PlaceMark::Outlet,
        Some(Some("seller")) => PlaceMark::Seller,
        Some(_) => return Err(unread(at)),
    };
    Ok(Tax {
        code: code(word(entry, "name")?)?,
        place,
        when: due(word(entry, "base")? == "net_price")?,
        base,
        value: TaxValue::Share(percent(word(entry, "rate")?).ok_or_else(|| unread(at))?),
        threshold: Vec::new(),
        payer,
        account: code(TAX_ACCOUNT)?,
    })
}

/// What one limit of a pack counts.
struct Shape {
    key: String,
    mark: PlaceMark,
    measure: Measure,
    scope: Scope,
    period: Period,
    types: Option<Counted>,
    when: Condition,
}

fn group(name: &str, types: Option<Counted>) -> Read<Group> {
    let movement_types = match types {
        None => None,
        Some(counted) => {
            let of = KINDS.iter().filter(|kind| kind.counts(counted));
            Some(
                of.map(|kind| code(kind.name))
                    .collect::<Read<BTreeSet<_>>>()?,
            )
        }
    };
    Ok(Group {
        code: code(name)?,
        movement_types,
    })
}

fn limit(name: &str, shape: &Shape, maximum: i64, currency: Currency) -> Read<Limit> {
    let balance = shape.measure == Measure::Balance;
    Ok(Limit {
        code: code(&format!("{name}.{}", currency.code()))?,
        measure: shape.measure,
        scope: shape.scope,
        side: if balance {
            Side::Receiver
        } else {
            Side::Source
        },
        period: shape.period,
        group: group(name, shape.types)?,
        when: shape.when.clone(),
        minimum: None,
        maximum: Some(maximum),
        currency: Some(currency),
        effect: Effect::Refuse,
        owner: Owner::Country,
        frees_on_return: !balance,
        hours: None,
    })
}

fn of_level(level: u8) -> Read<Vec<Shape>> {
    let when = Condition::is(CodeField::Level, [code(&format!("level{level}"))?]);
    let shape = |key: &str, measure, period, types| {
        let balance = measure == Measure::Balance;
        Shape {
            key: format!("limits.level{level}.{key}"),
            mark: PlaceMark::Home,
            measure,
            scope: if balance { Scope::Wallet } else { Scope::Party },
            period,
            types,
            when: when.clone(),
        }
    };
    let (amount, day) = (Measure::Amount, Period::Day);
    Ok(vec![
        shape("balanceMax", Measure::Balance, Period::Always, None),
        shape("paymentMax", amount, Period::Movement, Some(Counted::Debit)),
        shape("dayMax", amount, day, Some(Counted::Debit)),
        shape("monthMax", amount, Period::Month, Some(Counted::Debit)),
        shape("p2pDayMax", amount, day, Some(Counted::P2p)),
        shape("merchantDayMax", amount, day, Some(Counted::Merchant)),
    ])
}

/// The limits that no level names.
fn general(pack: &dyn CountryValues) -> Read<Vec<Shape>> {
    use Counted::{Bill, CashIn, CashOut, Debit};
    let channel = |name: &str| Ok(Condition::is(CodeField::Channel, [code(name)?]));
    let contactless = channel("contactless")?;
    let hours: i64 = number(pack, "devices.newDeviceHours")?;
    let young = Condition::Between(
        NumberField::DeviceAgeHours,
        None,
        Some(hours.saturating_sub(1)),
    );
    let new_device = if hours == 0 {
        Condition::Any(Vec::new())
    } else {
        young
    };
    let always = Condition::always;
    let (home, outlet) = (PlaceMark::Home, PlaceMark::Outlet);
    let shape = |key: &str, mark, scope, period, types, when| Shape {
        key: key.to_owned(),
        mark,
        measure: Measure::Amount,
        scope,
        period,
        types: Some(types),
        when,
    };
    let (party, agent) = (Scope::Party, Scope::Agent);
    let (day, week, one) = (Period::Day, Period::Week, Period::Movement);
    Ok(vec![
        shape("limits.cashInDayMax", outlet, party, day, CashIn, always()),
        shape(
            "limits.cashInWeekMax",
            outlet,
            party,
            week,
            CashIn,
            always(),
        ),
        shape(
            "limits.cashOutDayMax",
            outlet,
            party,
            day,
            CashOut,
            always(),
        ),
        shape(
            "limits.cashOutWeekMax",
            outlet,
            party,
            week,
            CashOut,
            always(),
        ),
        shape("agents.cashInDayMax", outlet, agent, day, CashIn, always()),
        shape(
            "agents.cashOutDayMax",
            outlet,
            agent,
            day,
            CashOut,
            always(),
        ),
        shape("limits.billDayMax", home, party, day, Bill, always()),
        shape("limits.billWeekMax", home, party, week, Bill, always()),
        shape(
            "limits.contactlessPaymentMax",
            home,
            party,
            one,
            Debit,
            contactless.clone(),
        ),
        shape(
            "limits.contactlessDayMax",
            home,
            party,
            day,
            Debit,
            contactless,
        ),
        shape(
            "limits.ussdDayMax",
            home,
            party,
            day,
            Debit,
            channel("ussd")?,
        ),
        shape("devices.newDeviceMax", home, party, one, Debit, new_device),
    ])
}

fn limits(pack: &dyn CountryValues, currencies: &[Currency]) -> Read<Vec<(PlaceMark, Limit)>> {
    let mut shapes = general(pack)?;
    for level in 0..4 {
        shapes.extend(of_level(level)?);
    }
    let mut all = Vec::new();
    for shape in &shapes {
        let name = shape.key.as_str();
        match pack.largest(name) {
            Stated::Unlimited => {}
            Stated::Units(units, currency) if units >= 0 => {
                all.push((shape.mark, limit(name, shape, units, currency)?));
            }
            Stated::Units(..) => return Err(unread(name)),
            Stated::Absent => {
                for currency in currencies {
                    all.push((shape.mark, limit(name, shape, 0, *currency)?));
                }
            }
        }
    }
    Ok(all)
}

fn clock(text: &str) -> Option<u16> {
    let (hour, minute) = text.split_once(':')?;
    let (hour, minute): (u16, u16) = (hour.parse().ok()?, minute.parse().ok()?);
    (minute < 60).then(|| hour.checked_mul(60)?.checked_add(minute))?
}

/// One entry of `limits.windows`: the named types in the hours of a day.
fn window(nth: usize, entry: &Value, currency: Currency) -> Read<(PlaceMark, Limit)> {
    let at = "limits.windows";
    let time = |text: &str| clock(text).ok_or_else(|| unread(at));
    let (from, to) = (time(word(entry, "from")?)?, time(word(entry, "to")?)?);
    let hours = |from| DayWindow::new(from, to).map_err(|_| unread(at));
    let choices = match entry.get("choice") {
        None => Vec::new(),
        Some(choice) => vec![hours(time(choice.as_str().ok_or_else(|| unread(at))?)?)?],
    };
    let types = entry.get("types").and_then(Value::as_array);
    let types = types.ok_or_else(|| unread(at))?.iter();
    let types: Read<BTreeSet<Code>> = types
        .map(|kind| code(kind.as_str().ok_or_else(|| unread(at))?))
        .collect();
    let amount = entry
        .get("amount")
        .and_then(whole)
        .ok_or_else(|| unread(at))?;
    let name = format!("{at}.{nth}");
    let shape = Shape {
        key: name.clone(),
        mark: PlaceMark::Customer,
        measure: Measure::Amount,
        scope: Scope::Party,
        period: Period::Day,
        types: None,
        when: Condition::always(),
    };
    let mut found = limit(&name, &shape, amount, currency)?;
    found.group.movement_types = Some(types?);
    found.hours = Some(LimitHours {
        hours: hours(from)?,
        choices,
    });
    Ok((PlaceMark::Customer, found))
}

/// `fees.max`: a largest fee for each movement type, one or two bands of amounts.
fn fee_maximum(pack: &dyn CountryValues, currencies: &[Currency]) -> Read<Vec<FeeMaximum>> {
    let at = "fees.max";
    let (table, unit) = need(pack, at)?;
    let table = match &table {
        Value::String(word) if word == "none" => return Ok(Vec::new()),
        Value::Object(table) => table,
        _ => return Err(unread(at)),
    };
    // A table without a unit is in the currency of the institution.
    let currency = unit.or_else(|| currencies.first().copied());
    let currency = currency.ok_or_else(|| unread(at))?;
    let mut all = Vec::new();
    for (kind, entry) in table {
        let mut band = |amounts, largest: Option<i64>| {
            all.push(FeeMaximum {
                movement_type: code(kind)?,
                amounts,
                largest: Money::new(currency, largest.ok_or_else(|| unread(at))?),
            });
            Ok::<_, Unread>(())
        };
        if let Some(members) = entry.as_object() {
            let member = |name: &str| members.get(name).and_then(whole);
            let up_to = member("upTo").filter(|_| members.len() == 3);
            let up_to = up_to.ok_or_else(|| unread(at))?;
            band((0, up_to), member("fee"))?;
            band((up_to.saturating_add(1), i64::MAX), member("above"))?;
        } else {
            band((0, i64::MAX), whole(entry))?;
        }
    }
    Ok(all)
}

fn not_above(pack: &dyn CountryValues) -> Read<Vec<(Code, Code)>> {
    let at = "fees.notAbove";
    entries(pack, at)?
        .iter()
        .map(|entry| {
            let pair = entry.as_str().and_then(|text| text.split_once("<="));
            let (first, second) = pair.ok_or_else(|| unread(at))?;
            Ok((code(first)?, code(second)?))
        })
        .collect()
}

/// The values of a place from its pack. `currencies` are those in which money moves: a key
/// that the pack does not have allows nothing in each of them.
///
/// # Errors
/// [`Unread`]: then there are no rules, and the movement types are off.
pub fn place_rules(
    pack: &dyn CountryValues,
    currencies: &[Currency],
) -> Result<PlaceRules, Unread> {
    let zone = need(pack, "calendar.timeZone")?.0;
    let zone = zone.as_str().and_then(|name| {
        let named = LocalZone::named(name);
        named.or_else(|_| LocalZone::with_rule(name)).ok()
    });
    let mut limits = limits(pack, currencies)?;
    let windows = entries(pack, "limits.windows")?;
    if !windows.is_empty() {
        // The list names no unit: its amounts are in the currency of the institution.
        let currency = currencies.first().copied();
        let currency = currency.ok_or_else(|| unread("limits.windows"))?;
        for (nth, entry) in windows.iter().enumerate() {
            limits.push(window(nth, entry, currency)?);
        }
    }
    Ok(PlaceRules {
        zone: zone.ok_or_else(|| unread("calendar.timeZone"))?,
        taxes: entries(pack, "taxes.list")?
            .iter()
            .map(tax)
            .collect::<Read<_>>()?,
        limits,
        fees_max: fee_maximum(pack, currencies)?,
        fees_not_above: not_above(pack)?,
        increase_notice_days: number(pack, "fees.increaseNoticeDays")?,
        raise_delay_hours: number(pack, "devices.limitRaiseDelayMinimum")?,
    })
}
