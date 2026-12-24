// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The fields of `risk.md` §15, conditions on them, and their evaluation with three values.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::rules::Catalog;
use crate::signals::signal;

/// The kind of a field, which decides its operators and values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Code,
    Flag,
    Number,
}

/// Every field that a rule may read, without the signals.
pub(crate) fn kind_of(field: &str) -> Option<Kind> {
    Some(match field {
        "kind"
        | "type"
        | "role"
        | "channel"
        | "assurance"
        | "started_by"
        | "source_kind"
        | "destination_kind"
        | "destination_country"
        | "approval_level"
        | "action"
        | "security_event"
        | "payee_check"
        | "sim_class"
        | "phone_call"
        | "remote_control"
        | "screen_shared"
        | "covered"
        | "system_outdated"
        | "network_class"
        | "party_rating"
        | "country"
        | "region" => Kind::Code,
        "watched" | "first_payment" | "related" => Kind::Flag,
        "amount" | "limit_share" | "party_age" | "last_act_age" | "security_event_age"
        | "limit_raise_age" | "staff_change_age" | "amount_ratio" | "payee_added_age"
        | "payee_told_age" | "device_age" | "session_age" | "outlet_distance" | "score"
        | "shop_age" | "payee_in_age" | "payee_payments" | "country_change_age" => Kind::Number,
        other => {
            signal(other)?;
            Kind::Number
        }
    })
}

/// A value of a fact or of a condition. Durations are seconds, amounts minor units.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Lit {
    Text(String),
    Flag(bool),
    Number(i64),
}

/// The known facts of one act. A field that is not here is `unknown`.
#[derive(Debug, Clone, Default)]
pub(crate) struct Facts(pub(crate) BTreeMap<String, Lit>);

impl Facts {
    pub(crate) fn text(&mut self, field: &str, value: &str) {
        self.0.insert(field.to_owned(), Lit::Text(value.to_owned()));
    }

    pub(crate) fn number(&mut self, field: &str, value: i64) {
        self.0.insert(field.to_owned(), Lit::Number(value));
    }

    pub(crate) fn flag(&mut self, field: &str, value: bool) {
        self.0.insert(field.to_owned(), Lit::Flag(value));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    Is,
    IsNot,
    In,
    NotIn,
    Known,
    Below,
    AtMost,
    AtLeast,
    Above,
    Between,
}

#[derive(Debug, Clone)]
pub(crate) enum Cond {
    All(Vec<Cond>),
    Any(Vec<Cond>),
    Not(Box<Cond>),
    Test {
        field: String,
        op: Op,
        values: Vec<Lit>,
    },
}

/// At most three levels of `all`, `any` and `not`.
pub(crate) fn depth_ok(cond: &Cond) -> bool {
    cond.depth() <= 3
}

impl Cond {
    pub(crate) fn read(value: &Value, catalog: &Catalog) -> Result<Self, &'static str> {
        Self::at(value, catalog, 0)
    }

    fn at(value: &Value, catalog: &Catalog, level: u8) -> Result<Self, &'static str> {
        let object = value.as_object().ok_or("a condition is not an object")?;
        if level > 3 {
            return Err("too deep or too long");
        }
        let next = level.saturating_add(1);
        let many = |list: &Value| {
            let list = list
                .as_array()
                .filter(|l| !l.is_empty() && l.len() <= catalog.limits.conditions.min(128));
            let list = list.ok_or("an empty or too long group")?;
            list.iter()
                .map(|v| Self::at(v, catalog, next))
                .collect::<Result<Vec<_>, _>>()
        };
        if object.len() == 1 {
            if let Some(list) = object.get("all") {
                return Ok(Self::All(many(list)?));
            }
            if let Some(list) = object.get("any") {
                return Ok(Self::Any(many(list)?));
            }
            if let Some(inner) = object.get("not") {
                return Ok(Self::Not(Box::new(Self::at(inner, catalog, next)?)));
            }
        }
        test(object, catalog)
    }

    fn depth(&self) -> usize {
        match self {
            Self::All(list) | Self::Any(list) => list
                .iter()
                .map(Self::depth)
                .max()
                .unwrap_or(0)
                .saturating_add(1),
            Self::Not(inner) => inner.depth().saturating_add(1),
            Self::Test { .. } => 0,
        }
    }

    pub(crate) fn nodes(&self) -> usize {
        match self {
            Self::All(list) | Self::Any(list) => {
                list.iter().map(Self::nodes).fold(1, usize::saturating_add)
            }
            Self::Not(inner) => inner.nodes().saturating_add(1),
            Self::Test { .. } => 1,
        }
    }

    /// For each field the values that its tests tell apart, and one that none names.
    pub(crate) fn probes(&self) -> BTreeMap<String, Vec<Lit>> {
        let mut found = BTreeMap::new();
        self.collect(&mut found);
        for values in found.values_mut() {
            values.sort();
            values.dedup();
        }
        found
    }

    fn collect(&self, into: &mut BTreeMap<String, Vec<Lit>>) {
        match self {
            Self::All(list) | Self::Any(list) => list.iter().for_each(|c| c.collect(into)),
            Self::Not(inner) => inner.collect(into),
            Self::Test { field, values, .. } => {
                let known = into.entry(field.clone()).or_default();
                match kind_of(field) {
                    Some(Kind::Flag) => known.extend([Lit::Flag(false), Lit::Flag(true)]),
                    Some(Kind::Code) => {
                        known.push(Lit::Text(String::new()));
                        known.extend(values.iter().cloned());
                    }
                    _ => {
                        known.extend([Lit::Number(0), Lit::Number(i64::MAX)]);
                        for value in values {
                            if let Lit::Number(n) = value {
                                let near = [n.saturating_sub(1), *n, n.saturating_add(1)];
                                known.extend(near.map(|n| Lit::Number(n.max(0))));
                            }
                        }
                    }
                }
            }
        }
    }

    pub(crate) fn fields<'a>(&'a self, into: &mut Vec<&'a str>) {
        match self {
            Self::All(list) | Self::Any(list) => list.iter().for_each(|c| c.fields(into)),
            Self::Not(inner) => inner.fields(into),
            Self::Test { field, .. } => into.push(field),
        }
    }

    /// Whether no facts can make it true, as far as one level shows it: an empty range, or
    /// bounds or values of one field in one `all` that exclude each other.
    pub(crate) fn never(&self) -> bool {
        match self {
            Self::All(list) => list.iter().any(Self::never) || excluded(list),
            Self::Any(list) => list.iter().all(Self::never),
            Self::Not(_) => false,
            Self::Test { op, values, .. } => {
                let (low, high) = range(*op, values);
                low > high
            }
        }
    }

    /// Neither true nor false where a value is unknown; only `known` is always clear.
    pub(crate) fn eval(&self, facts: &Facts) -> Option<bool> {
        match self {
            Self::All(list) => join(list, facts, false),
            Self::Any(list) => join(list, facts, true),
            Self::Not(inner) => inner.eval(facts).map(|b| !b),
            Self::Test { field, op, values } => {
                let fact = facts.0.get(field);
                if *op == Op::Known {
                    return Some(fact.is_some());
                }
                compare(*op, fact?, values)
            }
        }
    }
}

/// `any` is decided by one true condition, `all` by one false one.
fn join(list: &[Cond], facts: &Facts, decides: bool) -> Option<bool> {
    let mut unknown = false;
    for condition in list {
        match condition.eval(facts) {
            Some(result) if result == decides => return Some(decides),
            Some(_) => {}
            None => unknown = true,
        }
    }
    (!unknown).then_some(!decides)
}

fn compare(op: Op, fact: &Lit, values: &[Lit]) -> Option<bool> {
    Some(match op {
        Op::Is | Op::In => values.contains(fact),
        Op::IsNot | Op::NotIn => !values.contains(fact),
        _ => {
            let Lit::Number(number) = fact else {
                return None;
            };
            let (low, high) = range(op, values);
            (low..=high).contains(number)
        }
    })
}

/// The numbers that an ordering operator takes; everything for another operator.
fn range(op: Op, values: &[Lit]) -> (i64, i64) {
    let number = |i: usize| match values.get(i) {
        Some(Lit::Number(n)) => *n,
        _ => 0,
    };
    match op {
        Op::Below => (0, number(0).saturating_sub(1)),
        Op::AtMost => (0, number(0)),
        Op::AtLeast => (number(0), i64::MAX),
        Op::Above => (number(0).saturating_add(1), i64::MAX),
        Op::Between => (number(0), number(1)),
        _ => (i64::MIN, i64::MAX),
    }
}

fn excluded(list: &[Cond]) -> bool {
    let tests = list.iter().filter_map(|c| match c {
        Cond::Test { field, op, values } => Some((field, *op, values)),
        _ => None,
    });
    tests.clone().any(|(field, op, values)| {
        tests
            .clone()
            .filter(|(other, ..)| *other == field)
            .any(|(_, other, more)| {
                let ((a, b), (c, d)) = (range(op, values), range(other, more));
                a.max(c) > b.min(d) || (op == Op::Is && other == Op::Is && values != more)
            })
    })
}

fn test(object: &serde_json::Map<String, Value>, catalog: &Catalog) -> Result<Cond, &'static str> {
    if object
        .keys()
        .any(|k| !["field", "operator", "value"].contains(&k.as_str()))
    {
        return Err("an expression, a script or an unknown part");
    }
    let field = object
        .get("field")
        .and_then(Value::as_str)
        .ok_or("no field")?;
    let kind = kind_of(field).ok_or("unknown field")?;
    let op = object
        .get("operator")
        .and_then(Value::as_str)
        .ok_or("no operator")?;
    let op = operator(op, kind).ok_or("unknown operator")?;
    let named = object
        .get("value")
        .and_then(|v| v.get("threshold"))
        .and_then(Value::as_str)
        .and_then(|name| catalog.thresholds.get(name))
        .filter(|v| v.is_array());
    let value = named.or_else(|| object.get("value"));
    let values = match (op, value) {
        (Op::Known, None) => Vec::new(),
        (Op::Known, Some(_)) | (_, None) => return Err("a value that does not belong"),
        (Op::In | Op::NotIn | Op::Between, Some(Value::Array(list))) => {
            let fits = !list.is_empty() && list.len() <= catalog.limits.list.min(500);
            if !fits || (op == Op::Between && list.len() != 2) {
                return Err("can never match");
            }
            list.iter()
                .map(|v| literal(v, kind, field, catalog))
                .collect::<Result<_, _>>()?
        }
        (Op::In | Op::NotIn | Op::Between, Some(_)) => return Err("a list is needed"),
        (_, Some(value)) => vec![literal(value, kind, field, catalog)?],
    };
    Ok(Cond::Test {
        field: field.to_owned(),
        op,
        values,
    })
}

fn operator(word: &str, kind: Kind) -> Option<Op> {
    let number = kind == Kind::Number;
    Some(match word {
        "known" => Op::Known,
        "is" if !number => Op::Is,
        "is_not" if !number => Op::IsNot,
        "in" if !number => Op::In,
        "not_in" if !number => Op::NotIn,
        "below" if number => Op::Below,
        "at_most" if number => Op::AtMost,
        "at_least" if number => Op::AtLeast,
        "above" if number => Op::Above,
        "between" if number => Op::Between,
        _ => return None,
    })
}

/// A constant, a threshold of a pack, or a share of a key of the country pack.
fn literal(value: &Value, kind: Kind, field: &str, catalog: &Catalog) -> Result<Lit, &'static str> {
    let value = match value.as_object() {
        None => value.clone(),
        Some(object) if object.len() == 1 => {
            let name = object.get("threshold").and_then(Value::as_str);
            match name {
                Some(name) => catalog
                    .thresholds
                    .get(name)
                    .ok_or("unknown threshold")?
                    .clone(),
                None => share(object.get("share").ok_or("unknown value")?, catalog)?,
            }
        }
        Some(_) => return Err("unknown value"),
    };
    let found = match (kind, &value) {
        (Kind::Code, Value::String(text)) if text.len() <= 60 => Lit::Text(text.clone()),
        (Kind::Flag, Value::Bool(flag)) => Lit::Flag(*flag),
        (Kind::Number, Value::Number(n)) => Lit::Number(n.as_i64().ok_or("out of bounds")?),
        _ => return Err("a value of another kind"),
    };
    let most = match field {
        "score" => 1_000,
        _ => i64::MAX,
    };
    match found {
        Lit::Number(n) if !(0..=most).contains(&n) => Err("out of bounds"),
        found => Ok(found),
    }
}

fn share(value: &Value, catalog: &Catalog) -> Result<Value, &'static str> {
    let key = value
        .get("key")
        .and_then(Value::as_str)
        .ok_or("unknown value")?;
    let ppm = value.get("ppm").and_then(Value::as_i64).filter(|p| *p >= 0);
    let base = catalog
        .country_keys
        .get(key)
        .ok_or("unknown key of the country pack")?;
    let part = i128::from(*base).checked_mul(i128::from(ppm.ok_or("unknown value")?));
    let part = part.and_then(|p| p.checked_div(1_000_000));
    let part = part
        .and_then(|p| i64::try_from(p).ok())
        .ok_or("out of bounds")?;
    Ok(Value::from(part))
}
