// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which rule of a set applies: the most specific one, and exactly one.

use std::collections::BTreeSet;

use kit_money::Currency;

use crate::Code;
use crate::condition::{Condition, Truth};
use crate::error::PricingError;
use crate::facts::Facts;
use crate::finding::{Example, Finding};
use crate::region::{Allowed, Asked, Region, cut};

/// The currencies between which a rule counts: that of the amount and, for exchange, the other.
pub(crate) type Market = (Currency, Option<Currency>);

/// A rule with a condition in a set of which one is chosen.
pub(crate) trait Rule {
    fn code(&self) -> &Code;
    fn when(&self) -> &Condition;
    fn market(&self) -> Market;
}

/// Whether a set may leave cases without a rule.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Need {
    One,
    AtMostOne,
}

/// A part of the allowed cases and the rule that applies in it.
pub(crate) struct Case {
    pub(crate) market: Market,
    pub(crate) region: Region,
    pub(crate) rule: Option<usize>,
}

/// The rules in the order in which they are asked, the more specific one first, and every case.
pub(crate) struct Arranged {
    pub(crate) order: Vec<usize>,
    pub(crate) cases: Vec<Case>,
}

/// The parts in which each rule holds, by their numbers.
type Extents = Vec<BTreeSet<usize>>;

fn narrower(extents: &Extents, one: usize, other: usize) -> bool {
    let (Some(one), Some(other)) = (extents.get(one), extents.get(other)) else {
        return false;
    };
    one.len() < other.len() && one.is_subset(other)
}

/// A product seen from the currency of the amount alone.
pub(crate) fn in_source(allowed: &Allowed) -> (Market, &Allowed) {
    ((allowed.currency, None), allowed)
}

/// The regions that products allow, by market. A product without any value of a fact allows
/// nothing.
pub(crate) fn markets<'a>(
    allowed: impl IntoIterator<Item = (Market, &'a Allowed)>,
) -> Vec<(Market, Vec<Region>)> {
    let mut found: Vec<(Market, Vec<Region>)> = Vec::new();
    for (market, allowed) in allowed {
        let is_empty = allowed.channels.is_empty()
            || allowed.roles.is_empty()
            || allowed.levels.is_empty()
            || allowed.amounts.0 > allowed.amounts.1;
        if is_empty {
            continue;
        }
        match found.iter_mut().find(|(known, _)| *known == market) {
            Some((_, regions)) => regions.push(allowed.region()),
            None => found.push((market, vec![allowed.region()])),
        }
    }
    found
}

/// Checks that one rule applies to every allowed case and finds the order of the rules. A rule
/// may stand above another only if it is a special case of it; otherwise both overlap.
pub(crate) fn arrange<R: Rule>(
    rules: &[R],
    markets: Vec<(Market, Vec<Region>)>,
    need: Need,
) -> Result<Arranged, Finding> {
    let mut names = BTreeSet::new();
    if let Some(rule) = rules.iter().find(|rule| !names.insert(rule.code())) {
        return Err(Finding::SameCode(rule.code().clone()));
    }
    let mut parts = Vec::new();
    let mut extents: Extents = vec![BTreeSet::new(); rules.len()];
    for (market, regions) in markets {
        let in_market: Vec<(usize, &R)> = rules
            .iter()
            .enumerate()
            .filter(|(_, rule)| rule.market() == market)
            .collect();
        let asked: Vec<Asked<'_>> = in_market
            .iter()
            .map(|(_, rule)| Asked {
                when: rule.when(),
                instead: None,
            })
            .collect();
        for part in cut(regions, &asked)? {
            let number = parts.len();
            let holding: Vec<usize> = in_market
                .iter()
                .zip(&part.holds)
                .filter(|(_, holds)| **holds)
                .map(|((place, _), _)| *place)
                .collect();
            for place in &holding {
                if let Some(extent) = extents.get_mut(*place) {
                    extent.insert(number);
                }
            }
            parts.push((market, part.region, holding));
        }
    }
    let cases = parts
        .into_iter()
        .map(|(market, region, holding)| {
            let rule = one_of(rules, &extents, &holding, &region, market.0)?;
            if rule.is_none() && need == Need::One {
                return Err(Finding::Gap(Example::of(&region, market.0).into()));
            }
            Ok(Case {
                market,
                region,
                rule,
            })
        })
        .collect::<Result<_, _>>()?;
    let mut order: Vec<usize> = (0..rules.len()).collect();
    order.sort_by_key(|place| extents.get(*place).map_or(0, BTreeSet::len));
    Ok(Arranged { order, cases })
}

/// The one rule that is a special case of every other rule that holds here.
fn one_of<R: Rule>(
    rules: &[R],
    extents: &Extents,
    holding: &[usize],
    region: &Region,
    currency: Currency,
) -> Result<Option<usize>, Finding> {
    let size = |place: &usize| extents.get(*place).map_or(0, BTreeSet::len);
    let Some(chosen) = holding.iter().copied().min_by_key(size) else {
        return Ok(None);
    };
    let rival = holding
        .iter()
        .find(|other| **other != chosen && !narrower(extents, chosen, **other));
    match (rival.and_then(|other| rules.get(*other)), rules.get(chosen)) {
        (Some(second), Some(first)) => Err(Finding::Overlap {
            example: Example::of(region, currency).into(),
            first: first.code().clone(),
            second: second.code().clone(),
        }),
        _ => Ok(Some(chosen)),
    }
}

/// The rule for these facts, in the order that [`arrange`] found.
pub(crate) fn pick<'r, R: Rule>(
    rules: &'r [R],
    order: &[usize],
    market: Market,
    facts: &Facts,
) -> Result<Option<&'r R>, PricingError> {
    for rule in order.iter().filter_map(|place| rules.get(*place)) {
        if rule.market() != market {
            continue;
        }
        match rule.when().holds(facts) {
            Truth::Yes => return Ok(Some(rule)),
            Truth::No => {}
            Truth::Unknown => return Err(PricingError::Request { field: "facts" }),
        }
    }
    Ok(None)
}
