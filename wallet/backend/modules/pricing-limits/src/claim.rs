// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which limits apply to a movement, and what it takes from each counter.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use kit_ids::Instant;
use kit_money::{Currency, Money, PositiveMoney};

use crate::Code;
use crate::calculate::FreeMovements;
use crate::condition::Truth;
use crate::error::PricingError;
use crate::facts::{CodeField, Facts, NumberField};
use crate::limit::{Effect, Limit, Measure, Owner, Scope, Side};
use crate::limit_rules::{LimitRules, ReferenceRates};
use crate::period::{DayWindow, Period};
use crate::place::Places;

/// One side of a movement as limits see it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LimitSide {
    /// The facts about the party, its device and the channel. A fact that is left out counts as
    /// if every limit that asks for it applied.
    pub facts: Facts,
    /// The places of this side.
    pub places: Places,
    /// The names of the counters: party, wallet, device and so on.
    pub keys: BTreeMap<Scope, Code>,
}

/// A movement for which limits are checked.
#[derive(Debug, Clone)]
pub struct LimitRequest {
    /// The type of the movement.
    pub movement_type: Code,
    /// The moment at which it counts.
    pub at: Instant,
    /// The amount that is sent.
    pub sent: PositiveMoney,
    /// The amount that is received.
    pub received: PositiveMoney,
    /// The side from which money goes, if it is a customer of the institution.
    pub source: Option<LimitSide>,
    /// The side to which money comes, if it is a customer of the institution.
    pub receiver: Option<LimitSide>,
    /// Whether the person who approves is the receiver, for example of a top-up. Only then does
    /// a refusal say more than that the receiver cannot receive this amount.
    pub receiver_approves: bool,
    /// The name of the receiver for limits on pairs and on the number of receivers.
    pub counterparty: Option<Code>,
    /// The effects above a maximum that are already fulfilled: a stronger approval was given, or
    /// staff have decided.
    pub fulfilled: BTreeSet<Effect>,
    /// The free movement that the price has promised.
    pub free: Option<FreeMovements>,
}

/// A value that a customer or staff have set for one customer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Personal {
    /// Own limits by group and period.
    pub own: Vec<OwnValue>,
    /// Hours that the customer has chosen, by limit.
    pub hours: Vec<(Code, DayWindow)>,
    /// Higher limits that staff have granted, by limit.
    pub temporary: Vec<(Code, i64)>,
}

/// An own limit of a customer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnValue {
    /// The group of movements.
    pub group: Code,
    /// `Movement` or `Day`.
    pub period: Period,
    /// The largest amount, or nothing for no own limit.
    pub maximum: Option<Money>,
    /// A higher value that has not started: the value and its start.
    pub waiting: Option<(Option<Money>, Instant)>,
}

/// The name of one counter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CounterKey {
    pub(crate) limit: Code,
    pub(crate) scope: Scope,
    pub(crate) value: Code,
    pub(crate) measure: Measure,
    pub(crate) currency: Option<Currency>,
    pub(crate) period: Period,
    pub(crate) ends: Option<Instant>,
}

/// One limit on a counter or on the movement itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Check {
    pub(crate) limit: Code,
    pub(crate) scope: Scope,
    pub(crate) side: Side,
    pub(crate) measure: Measure,
    pub(crate) period: Period,
    pub(crate) currency: Option<Currency>,
    pub(crate) owner: Owner,
    pub(crate) effect: Effect,
    pub(crate) minimum: Option<i64>,
    pub(crate) maximum: Option<i64>,
    pub(crate) waiting: Option<(Option<i64>, Instant)>,
    pub(crate) is_free_movement: bool,
}

/// What a movement takes from one counter, or its own value if there is no counter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Claim {
    pub(crate) counter: Option<CounterKey>,
    pub(crate) value: i64,
    pub(crate) receiver: Option<Code>,
    pub(crate) frees: bool,
    pub(crate) checks: Vec<Check>,
}

/// Whether a movement counts for a limit at its moment.
pub(crate) enum Counted {
    /// In the period with this end, if it has a fixed one.
    Until(Option<Instant>),
    /// The limit does not hold at this hour.
    NotNow,
}

impl CounterKey {
    /// Everything that tells two counters apart, in the order in which they are sorted.
    fn parts(
        &self,
    ) -> (
        &Code,
        Scope,
        &Code,
        Measure,
        Option<&str>,
        Period,
        Option<Instant>,
    ) {
        let currency = self.currency.map(Currency::code);
        let Self {
            limit,
            scope,
            value,
            measure,
            period,
            ends,
            ..
        } = self;
        (limit, *scope, value, *measure, currency, *period, *ends)
    }
}

impl Ord for CounterKey {
    fn cmp(&self, other: &Self) -> Ordering {
        self.parts().cmp(&other.parts())
    }
}

impl PartialOrd for CounterKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

const INSTITUTION: &str = "institution";

fn missing(scope: Scope) -> PricingError {
    PricingError::Request {
        field: scope.as_str(),
    }
}

/// The name of the counter for a scope. A pair is the source and the receiver together.
fn counter_value(
    scope: Scope,
    side: &LimitSide,
    request: &LimitRequest,
) -> Result<Code, PricingError> {
    match scope {
        Scope::Institution => Code::parse(INSTITUTION),
        Scope::Pair => {
            let source = request
                .source
                .as_ref()
                .and_then(|side| side.keys.get(&Scope::Party));
            let (one, other) = source
                .zip(request.counterparty.as_ref())
                .ok_or_else(|| missing(scope))?;
            // The sign between the names must not stand in one of them.
            if [one, other].iter().any(|name| name.as_str().contains(':')) {
                return Err(missing(scope));
            }
            Code::parse(&format!("{one}:{other}")).map_err(|_| missing(scope))
        }
        _ => side.keys.get(&scope).cloned().ok_or_else(|| missing(scope)),
    }
}

impl LimitRules {
    /// Everything that a movement takes, one entry for each counter, in the order in which
    /// counters are always opened.
    pub(crate) fn claims(
        &self,
        request: &LimitRequest,
        rates: &ReferenceRates,
        source: &Personal,
        receiver: &Personal,
    ) -> Result<Vec<Claim>, PricingError> {
        let mut claims = Vec::new();
        let sides = [
            (Side::Source, request.source.as_ref(), request.sent, source),
            (
                Side::Receiver,
                request.receiver.as_ref(),
                request.received,
                receiver,
            ),
        ];
        for (side, party, amount, personal) in sides {
            let Some(party) = party else { continue };
            let applying = Applying {
                rules: self,
                request,
                rates,
                party,
                side,
                amount,
                personal,
            };
            applying.limits(&mut claims)?;
            if side == Side::Source {
                applying.own_limits(&mut claims)?;
                applying.free_movement(&mut claims)?;
            }
        }
        Ok(claims)
    }

    /// The period in which a movement at this moment counts for a limit.
    pub(crate) fn period_end(
        &self,
        limit: &Limit,
        places: &Places,
        chosen: &[(Code, DayWindow)],
        at: Instant,
    ) -> Result<Counted, PricingError> {
        let Some(hours) = &limit.hours else {
            return self.calendar().end_of(limit.period, at).map(Counted::Until);
        };
        let place = places.customer.as_ref().ok_or(PricingError::Request {
            field: "places.customer",
        })?;
        let own = chosen
            .iter()
            .find(|(code, _)| *code == limit.code)
            .map(|(_, hours)| *hours);
        // A choice that the pack no longer offers falls back to the hours of the pack.
        let own = own
            .filter(|own| hours.choices.contains(own))
            .unwrap_or(hours.hours);
        let end = own.end_of(&self.packs().rules(place)?.zone, at)?;
        Ok(match end {
            Some(end) => Counted::Until(Some(end).filter(|_| limit.period != Period::Movement)),
            None => Counted::NotNow,
        })
    }
}

/// One side of a movement together with everything that decides about it.
struct Applying<'a> {
    rules: &'a LimitRules,
    request: &'a LimitRequest,
    rates: &'a ReferenceRates,
    party: &'a LimitSide,
    side: Side,
    amount: PositiveMoney,
    personal: &'a Personal,
}

impl Applying<'_> {
    fn limits(&self, claims: &mut Vec<Claim>) -> Result<(), PricingError> {
        let of_packs = self.rules.packs().limits(&self.party.places)?;
        for limit in of_packs.into_iter().chain(&self.rules.set().limits) {
            if limit.side != self.side || !limit.group.counts(&self.request.movement_type) {
                continue;
            }
            let units = match limit.currency {
                Some(currency) => {
                    let value = self.rates.value_in(self.amount.money(), currency)?;
                    Some(value.minor_units())
                }
                None => None,
            };
            let mut facts = self.party.facts.clone();
            facts = facts.with(CodeField::MovementType, self.request.movement_type.clone());
            if let Some(units) = units {
                facts = facts.with_number(NumberField::Amount, units);
            }
            // An unknown fact never switches a limit off.
            if limit.when.holds(&facts) == Truth::No {
                continue;
            }
            self.limit(limit, units.unwrap_or(1), claims)?;
        }
        Ok(())
    }

    fn limit(
        &self,
        limit: &Limit,
        value: i64,
        claims: &mut Vec<Claim>,
    ) -> Result<(), PricingError> {
        let (places, at) = (&self.party.places, self.request.at);
        let Counted::Until(ends) =
            self.rules
                .period_end(limit, places, &self.personal.hours, at)?
        else {
            return Ok(());
        };
        let is_own = matches!(limit.owner, Owner::Institution | Owner::Product);
        let raised = self
            .personal
            .temporary
            .iter()
            .find(|(code, _)| is_own && *code == limit.code);
        let maximum = match (limit.maximum, raised) {
            (Some(maximum), Some((_, raised))) => Some(maximum.max(*raised)),
            (maximum, _) => maximum,
        };
        let check = Check {
            maximum,
            side: self.side,
            ..Check::of(limit)
        };
        let receiver = match limit.measure {
            Measure::Receivers => {
                let name = self.request.counterparty.clone();
                Some(name.ok_or(PricingError::Request {
                    field: "counterparty",
                })?)
            }
            _ => None,
        };
        let counter = self.counter(&check, ends)?;
        let frees = limit.frees_on_return;
        join(
            claims,
            Claim {
                counter,
                value,
                receiver,
                frees,
                checks: vec![check],
            },
        );
        Ok(())
    }

    fn counter(
        &self,
        check: &Check,
        ends: Option<Instant>,
    ) -> Result<Option<CounterKey>, PricingError> {
        if check.period == Period::Movement {
            return Ok(None);
        }
        Ok(Some(CounterKey {
            limit: check.limit.clone(),
            scope: check.scope,
            value: counter_value(check.scope, self.party, self.request)?,
            measure: check.measure,
            currency: check.currency,
            period: check.period,
            ends,
        }))
    }

    /// Own limits. The day is counted for every group, also without a limit, so that a limit
    /// that is set in the afternoon knows the morning.
    fn own_limits(&self, claims: &mut Vec<Claim>) -> Result<(), PricingError> {
        let currency = self.rules.set().own_currency;
        let groups = &self.rules.set().own_groups;
        let value = self
            .rates
            .value_in(self.amount.money(), currency)?
            .minor_units();
        for group in groups
            .iter()
            .filter(|group| group.counts(&self.request.movement_type))
        {
            for period in [Period::Movement, Period::Day] {
                let mut own = self.personal.own.iter();
                let own = own.find(|own| own.group == group.code && own.period == period);
                if own.is_none() && period == Period::Movement {
                    continue;
                }
                let units = |money: Money| {
                    if money.currency() == currency {
                        Ok(money.minor_units())
                    } else {
                        self.rates.value_in(money, currency).map(Money::minor_units)
                    }
                };
                let maximum = own.and_then(|own| own.maximum).map(units).transpose()?;
                let waiting = match own.and_then(|own| own.waiting) {
                    Some((raised, start)) => Some((raised.map(units).transpose()?, start)),
                    None => None,
                };
                let check = Check {
                    maximum,
                    waiting,
                    ..Check::own(&group.code, period, currency)
                };
                let ends = self.rules.calendar().end_of(period, self.request.at)?;
                let counter = self.counter(&check, ends)?;
                let claim = Claim {
                    counter,
                    value,
                    receiver: None,
                    frees: true,
                    checks: vec![check],
                };
                join(claims, claim);
            }
        }
        Ok(())
    }

    /// The free movement that the price has promised. It is taken like an amount, so that two
    /// movements at the same time cannot both be the last free one.
    fn free_movement(&self, claims: &mut Vec<Claim>) -> Result<(), PricingError> {
        let Some(free) = self.request.free.as_ref().filter(|free| free.left > 0) else {
            return Ok(());
        };
        let check = Check::free(free);
        let ends = self
            .rules
            .calendar()
            .end_of(check.period, self.request.at)?;
        let counter = self.counter(&check, ends)?;
        join(
            claims,
            Claim {
                counter,
                value: 1,
                receiver: None,
                frees: true,
                checks: vec![check],
            },
        );
        Ok(())
    }
}

impl Check {
    fn of(limit: &Limit) -> Self {
        Self {
            limit: limit.code.clone(),
            scope: limit.scope,
            side: limit.side,
            measure: limit.measure,
            period: limit.period,
            currency: limit.currency,
            owner: limit.owner,
            effect: limit.effect,
            minimum: limit.minimum,
            maximum: limit.maximum,
            waiting: None,
            is_free_movement: false,
        }
    }

    /// An own limit of the customer without a maximum yet.
    pub(crate) fn own(group: &Code, period: Period, currency: Currency) -> Self {
        Self {
            limit: Code::with_prefix("own", group),
            scope: Scope::Party,
            side: Side::Source,
            measure: Measure::Amount,
            period,
            currency: Some(currency),
            owner: Owner::Customer,
            effect: Effect::Refuse,
            minimum: None,
            maximum: None,
            waiting: None,
            is_free_movement: false,
        }
    }

    /// The free movements of a fee rule.
    pub(crate) fn free(free: &FreeMovements) -> Self {
        Self {
            limit: Code::with_prefix("free", &free.rule),
            scope: Scope::Party,
            side: Side::Source,
            measure: Measure::Count,
            period: free.allowance.period,
            currency: None,
            owner: Owner::Institution,
            effect: Effect::Refuse,
            minimum: None,
            maximum: Some(i64::from(free.allowance.count)),
            waiting: None,
            is_free_movement: true,
        }
    }
}

/// Adds a claim. Two packs can name the same limit; the movement then counts once and has to
/// pass both.
fn join(claims: &mut Vec<Claim>, claim: Claim) {
    let same = claims
        .iter_mut()
        .find(|known| known.counter.is_some() && known.counter == claim.counter);
    match same {
        Some(known) => {
            known.frees = known.frees && claim.frees;
            known.checks.extend(claim.checks);
        }
        None => claims.push(claim),
    }
}
