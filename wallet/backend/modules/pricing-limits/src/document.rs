// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The documents of fees, commission, rates and limits (§2). They are read strictly: an unknown
//! field, a fraction, a missing field or an unknown word refuses the whole document.

use std::collections::BTreeSet;

use kit_money::{Currency, Instant, Ppm};
use serde_json::{Map, Value};

use crate::{
    Band, BandValue, Charge, ChargePayer, Code, CodeField, CommissionBase, CommissionPlan,
    CommissionRule, CommissionShares, Condition, DayWindow, Effect, FeeRule, FeeSchedule,
    FreeAllowance, GiveBack, Group, Limit, LimitHours, LimitSet, MarginRule, MarginSet, Measure,
    NumberField, Owner, Payer, Period, Receiver, Scope, Side, Tariff, TariffKind, Withholding,
};

/// The most entries of one list of a document.
const MOST: usize = 1_000;

/// Why a document cannot be read. It names no content of the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unreadable {
    /// A field that the format does not have.
    UnknownField,
    /// A field that has to be there.
    MissingField,
    /// A number with a fraction or outside its range.
    NotAWholeNumber,
    /// A value of another form or an unknown word.
    BadValue,
}

impl Unreadable {
    /// The name in the findings of a check.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnknownField => "unknown_field",
            Self::MissingField => "missing_field",
            Self::NotAWholeNumber => "not_a_whole_number",
            Self::BadValue => "bad_value",
        }
    }
}

type Read<T> = Result<T, Unreadable>;

/// An object of which every field has to be taken.
struct Fields<'v> {
    all: &'v Map<String, Value>,
    taken: BTreeSet<&'static str>,
}

impl<'v> Fields<'v> {
    fn of(value: &'v Value) -> Read<Self> {
        let all = value.as_object().ok_or(Unreadable::BadValue)?;
        Ok(Self {
            all,
            taken: BTreeSet::new(),
        })
    }

    fn may(&mut self, name: &'static str) -> Option<&'v Value> {
        self.taken.insert(name);
        self.all.get(name)
    }

    fn need(&mut self, name: &'static str) -> Read<&'v Value> {
        self.may(name).ok_or(Unreadable::MissingField)
    }

    fn done(self) -> Read<()> {
        let unknown = self.all.keys().any(|k| !self.taken.contains(k.as_str()));
        if unknown {
            Err(Unreadable::UnknownField)
        } else {
            Ok(())
        }
    }
}

fn whole(value: &Value) -> Read<i64> {
    value.as_i64().ok_or(Unreadable::NotAWholeNumber)
}

fn amount(value: &Value) -> Read<i64> {
    let units = whole(value)?;
    if units < 0 {
        return Err(Unreadable::NotAWholeNumber);
    }
    Ok(units)
}

fn small<T: TryFrom<i64>>(value: &Value) -> Read<T> {
    T::try_from(amount(value)?).map_err(|_| Unreadable::NotAWholeNumber)
}

fn share(value: &Value) -> Read<Ppm> {
    Ppm::new(small(value)?).map_err(|_| Unreadable::NotAWholeNumber)
}

fn text(value: &Value) -> Read<&str> {
    value.as_str().ok_or(Unreadable::BadValue)
}

fn flag(value: &Value) -> Read<bool> {
    value.as_bool().ok_or(Unreadable::BadValue)
}

fn code(value: &Value) -> Read<Code> {
    Code::parse(text(value)?).map_err(|_| Unreadable::BadValue)
}

fn currency(value: &Value) -> Read<Currency> {
    Currency::parse(text(value)?).map_err(|_| Unreadable::BadValue)
}

fn list<T>(value: &Value, each: impl Fn(&Value) -> Read<T>) -> Read<Vec<T>> {
    let items = value.as_array().ok_or(Unreadable::BadValue)?;
    if items.len() > MOST {
        return Err(Unreadable::BadValue);
    }
    items.iter().map(each).collect()
}

fn word<T: Copy>(value: &Value, all: &[(&str, T)]) -> Read<T> {
    let found = text(value)?;
    let known = all.iter().find(|(name, _)| *name == found);
    known.map(|(_, v)| *v).ok_or(Unreadable::BadValue)
}

const PERIODS: [Period; 9] = [
    Period::Movement,
    Period::Hour,
    Period::Day,
    Period::Week,
    Period::Month,
    Period::Year,
    Period::Rolling24h,
    Period::Rolling30d,
    Period::Always,
];

fn period(value: &Value) -> Read<Period> {
    let all = PERIODS.map(|p| (p.as_str(), p));
    word(value, &all)
}

const FACTS: [CodeField; 10] = [
    CodeField::MovementType,
    CodeField::Channel,
    CodeField::Role,
    CodeField::Level,
    CodeField::Segment,
    CodeField::Route,
    CodeField::PayeeKind,
    CodeField::AgentClass,
    CodeField::Region,
    CodeField::Assurance,
];

/// One test of a condition. All tests of a list have to hold.
fn test(value: &Value) -> Read<Condition> {
    let mut f = Fields::of(value)?;
    let fact = f.need("fact")?;
    let numbers = [
        ("amount", NumberField::Amount),
        ("relation_age_hours", NumberField::RelationAgeHours),
        ("device_age_hours", NumberField::DeviceAgeHours),
        ("security_event_hours", NumberField::SecurityEventHours),
    ];
    if let Ok(number) = word(fact, &numbers) {
        let from = f.may("from").map(amount).transpose()?;
        let to = f.may("to").map(amount).transpose()?;
        f.done()?;
        if from.is_none() && to.is_none() || from > to && to.is_some() {
            return Err(Unreadable::BadValue);
        }
        return Ok(Condition::Between(number, from, to));
    }
    let field = word(fact, &FACTS.map(|c| (c.as_str(), c)))?;
    let (within, without) = (f.may("in"), f.may("notIn"));
    f.done()?;
    let set = |v| -> Read<BTreeSet<Code>> {
        let values: BTreeSet<Code> = list(v, code)?.into_iter().collect();
        if values.is_empty() {
            return Err(Unreadable::BadValue);
        }
        Ok(values)
    };
    match (within, without) {
        (Some(v), None) => Ok(Condition::Is(field, set(v)?)),
        (None, Some(v)) => Ok(Condition::Not(Box::new(Condition::Is(field, set(v)?)))),
        _ => Err(Unreadable::BadValue),
    }
}

fn condition(value: &Value) -> Read<Condition> {
    Ok(Condition::All(list(value, test)?))
}

fn band(value: &Value) -> Read<Band> {
    let mut f = Fields::of(value)?;
    let from = amount(f.need("from")?)?;
    let to = f.may("to").map(amount).transpose()?;
    let value = match (f.may("amount"), f.may("share")) {
        (Some(v), None) => BandValue::Fixed(amount(v)?),
        (None, Some(v)) => BandValue::Share(share(v)?),
        _ => return Err(Unreadable::BadValue),
    };
    f.done()?;
    Ok(Band { from, to, value })
}

/// `kind` with its value, `minimum` and `maximum` of an object that may have more fields.
fn tariff(f: &mut Fields<'_>) -> Read<Tariff> {
    let kind = match text(f.need("kind")?)? {
        "fixed" => TariffKind::Fixed(amount(f.need("amount")?)?),
        "share" => TariffKind::Share(share(f.need("share")?)?),
        "bands" => TariffKind::Bands(list(f.need("bands")?, band)?),
        _ => return Err(Unreadable::BadValue),
    };
    let minimum = f.may("minimum").map(amount).transpose()?;
    let maximum = f.may("maximum").map(amount).transpose()?;
    if matches!((minimum, maximum), (Some(low), Some(high)) if low > high) {
        return Err(Unreadable::BadValue);
    }
    Ok(Tariff {
        kind,
        minimum,
        maximum,
    })
}

const PAYERS: [(&str, Payer); 3] = [
    ("source", Payer::Source),
    ("receiver", Payer::Receiver),
    ("institution", Payer::Institution),
];

fn payer_part(value: &Value) -> Read<(Payer, Ppm)> {
    let mut f = Fields::of(value)?;
    let part = (word(f.need("payer")?, &PAYERS)?, share(f.need("share")?)?);
    f.done()?;
    Ok(part)
}

fn charge(value: &Value) -> Read<Charge> {
    let mut f = Fields::of(value)?;
    let payer = match (f.may("payer"), f.may("payers")) {
        (Some(v), None) => ChargePayer::One(word(v, &PAYERS)?),
        (None, Some(v)) => ChargePayer::Divided(list(v, payer_part)?),
        _ => return Err(Unreadable::BadValue),
    };
    let charge = Charge {
        code: code(f.need("code")?)?,
        tariff: tariff(&mut f)?,
        payer,
    };
    f.done()?;
    Ok(charge)
}

fn free(value: &Value) -> Read<FreeAllowance> {
    let mut f = Fields::of(value)?;
    let free = FreeAllowance {
        count: small(f.need("count")?)?,
        period: period(f.need("period")?)?,
        institution_pays_tax: flag(f.need("institutionPaysTax")?)?,
    };
    f.done()?;
    Ok(free)
}

const GIVE_BACK: [(&str, GiveBack); 3] = [
    ("full", GiveBack::Full),
    ("share", GiveBack::Proportion),
    ("none", GiveBack::None),
];

fn fee_rule(value: &Value) -> Read<FeeRule> {
    let mut f = Fields::of(value)?;
    let rule = FeeRule {
        code: code(f.need("code")?)?,
        currency: currency(f.need("currency")?)?,
        when: condition(f.need("when")?)?,
        charges: list(f.need("charges")?, charge)?,
        free: f.may("free").map(free).transpose()?,
        give_back: word(f.need("giveBack")?, &GIVE_BACK)?,
    };
    f.done()?;
    Ok(rule)
}

/// `code`, `version` and `effectiveFrom`, which every document has.
fn head(f: &mut Fields<'_>) -> Read<(Code, u32, Instant)> {
    let at = Instant::parse(text(f.need("effectiveFrom")?)?);
    Ok((
        code(f.need("code")?)?,
        small(f.need("version")?)?,
        at.map_err(|_| Unreadable::BadValue)?,
    ))
}

/// A document of the kind `fees`.
///
/// # Errors
/// [`Unreadable`] for everything that is not exactly the format.
pub fn fees(document: &Value) -> Result<FeeSchedule, Unreadable> {
    let mut f = Fields::of(document)?;
    let (code, version, effective_from) = head(&mut f)?;
    let rules = list(f.need("rules")?, fee_rule)?;
    f.done()?;
    Ok(FeeSchedule {
        code,
        version,
        effective_from,
        rules,
    })
}

const RECEIVERS: [Receiver; 4] = [
    Receiver::Agent,
    Receiver::Assistant,
    Receiver::SuperAgent,
    Receiver::Partner,
];

fn receiver(value: &Value) -> Read<Receiver> {
    word(value, &RECEIVERS.map(|r| (r.as_str(), r)))
}

fn part(value: &Value) -> Read<(Receiver, Ppm)> {
    let mut f = Fields::of(value)?;
    let part = (receiver(f.need("receiver")?)?, share(f.need("share")?)?);
    f.done()?;
    Ok(part)
}

fn each(value: &Value) -> Read<(Receiver, Tariff)> {
    let mut f = Fields::of(value)?;
    let each = (receiver(f.need("receiver")?)?, tariff(&mut f)?);
    f.done()?;
    Ok(each)
}

fn whole_tariff(value: &Value) -> Read<Tariff> {
    let mut f = Fields::of(value)?;
    let found = tariff(&mut f)?;
    f.done()?;
    Ok(found)
}

fn commission_rule(value: &Value) -> Read<CommissionRule> {
    let mut f = Fields::of(value)?;
    let shares = match (f.may("total"), f.may("parts"), f.may("each")) {
        (Some(total), Some(parts), None) => CommissionShares::Divided {
            total: whole_tariff(total)?,
            parts: list(parts, part)?,
        },
        (None, None, Some(all)) => CommissionShares::Each(list(all, each)?),
        _ => return Err(Unreadable::BadValue),
    };
    let base = [
        ("amount", CommissionBase::Amount),
        ("charges", CommissionBase::Charges),
    ];
    let rule = CommissionRule {
        code: code(f.need("code")?)?,
        currency: currency(f.need("currency")?)?,
        when: condition(f.need("when")?)?,
        base: word(f.need("base")?, &base)?,
        shares,
    };
    f.done()?;
    Ok(rule)
}

fn withholding(value: &Value) -> Read<Withholding> {
    let mut f = Fields::of(value)?;
    let found = Withholding {
        code: code(f.need("code")?)?,
        receiver: receiver(f.need("receiver")?)?,
        share: share(f.need("share")?)?,
        account: code(f.need("account")?)?,
    };
    f.done()?;
    Ok(found)
}

/// A document of the kind `commission`.
///
/// # Errors
/// [`Unreadable`] for everything that is not exactly the format.
pub fn commission(document: &Value) -> Result<CommissionPlan, Unreadable> {
    let mut f = Fields::of(document)?;
    let (code, version, effective_from) = head(&mut f)?;
    let plan = CommissionPlan {
        code,
        version,
        effective_from,
        rules: list(f.need("rules")?, commission_rule)?,
        withholding: list(f.need("withholding")?, withholding)?,
        clawback: word(f.need("clawback")?, &GIVE_BACK)?,
        same_pair_within: f.may("samePairWithin").map(period).transpose()?,
    };
    f.done()?;
    Ok(plan)
}

fn margin_rule(value: &Value) -> Read<MarginRule> {
    let mut f = Fields::of(value)?;
    let rule = MarginRule {
        code: code(f.need("code")?)?,
        from: currency(f.need("from")?)?,
        to: currency(f.need("to")?)?,
        when: condition(f.need("when")?)?,
        margin: share(f.need("margin")?)?,
    };
    f.done()?;
    Ok(rule)
}

/// A document of the kind `rates`.
///
/// # Errors
/// [`Unreadable`] for everything that is not exactly the format.
pub fn rates(document: &Value) -> Result<MarginSet, Unreadable> {
    let mut f = Fields::of(document)?;
    let (code, version, effective_from) = head(&mut f)?;
    let rules = list(f.need("rules")?, margin_rule)?;
    f.done()?;
    Ok(MarginSet {
        code,
        version,
        effective_from,
        rules,
    })
}

fn group(value: &Value) -> Read<Group> {
    let mut f = Fields::of(value)?;
    let types = f.may("movementTypes").map(|v| list(v, code)).transpose()?;
    let group = Group {
        code: code(f.need("code")?)?,
        movement_types: types.map(|all| all.into_iter().collect()),
    };
    f.done()?;
    Ok(group)
}

fn window(f: &mut Fields<'_>) -> Read<DayWindow> {
    let (from, to) = (small(f.need("from")?)?, small(f.need("to")?)?);
    DayWindow::new(from, to).map_err(|_| Unreadable::BadValue)
}

fn choice(value: &Value) -> Read<DayWindow> {
    let mut f = Fields::of(value)?;
    let found = window(&mut f)?;
    f.done()?;
    Ok(found)
}

fn hours(value: &Value) -> Read<LimitHours> {
    let mut f = Fields::of(value)?;
    let found = LimitHours {
        hours: window(&mut f)?,
        choices: list(f.need("choices")?, choice)?,
    };
    f.done()?;
    Ok(found)
}

/// What is counted and where: the first half of a limit.
fn counted(f: &mut Fields<'_>) -> Read<(Code, Measure, Scope, Side, Period)> {
    let measures = [
        Measure::Amount,
        Measure::Count,
        Measure::Balance,
        Measure::Receivers,
    ];
    let scopes = [
        Scope::Party,
        Scope::Wallet,
        Scope::Device,
        Scope::Outlet,
        Scope::Agent,
        Scope::Merchant,
        Scope::Channel,
        Scope::Pair,
        Scope::Institution,
    ];
    let sides = [("source", Side::Source), ("receiver", Side::Receiver)];
    Ok((
        code(f.need("code")?)?,
        word(f.need("measure")?, &measures.map(|m| (m.as_str(), m)))?,
        word(f.need("scope")?, &scopes.map(|s| (s.as_str(), s)))?,
        word(f.need("side")?, &sides)?,
        period(f.need("period")?)?,
    ))
}

/// A limit of a document. The limits of a country stand in its pack and those of customers and
/// staff are set for one person, so a document states only the institution's and the products'.
fn limit(value: &Value) -> Read<Limit> {
    let mut f = Fields::of(value)?;
    let (code_, measure, scope, side, period_) = counted(&mut f)?;
    let effects = [
        ("refuse", Effect::Refuse),
        ("approve+", Effect::ApproveMore),
        ("hold", Effect::Hold),
    ];
    let owners = [
        ("institution", Owner::Institution),
        ("product", Owner::Product),
    ];
    let limit = Limit {
        code: code_,
        measure,
        scope,
        side,
        period: period_,
        group: group(f.need("group")?)?,
        when: condition(f.need("when")?)?,
        minimum: f.may("minimum").map(amount).transpose()?,
        maximum: f.may("maximum").map(amount).transpose()?,
        currency: f.may("currency").map(currency).transpose()?,
        effect: word(f.need("effect")?, &effects)?,
        owner: word(f.need("owner")?, &owners)?,
        frees_on_return: flag(f.need("freesOnReturn")?)?,
        hours: f.may("hours").map(hours).transpose()?,
    };
    f.done()?;
    Ok(limit)
}

/// A document of the kind `limits`.
///
/// # Errors
/// [`Unreadable`] for everything that is not exactly the format.
pub fn limits(document: &Value) -> Result<LimitSet, Unreadable> {
    let mut f = Fields::of(document)?;
    let (code, version, effective_from) = head(&mut f)?;
    let set = LimitSet {
        code,
        version,
        effective_from,
        limits: list(f.need("limits")?, limit)?,
        own_groups: list(f.need("ownGroups")?, group)?,
        own_currency: currency(f.need("ownCurrency")?)?,
    };
    f.done()?;
    Ok(set)
}
