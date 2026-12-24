// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The limits that hold for an institution: those of its packs and its own version, checked
//! against each other.

use std::collections::BTreeSet;

use kit_money::{Currency, Money};

use crate::Code;
use crate::choose::{in_source, markets};
use crate::condition::Truth;
use crate::error::{PricingError, PricingRefusal};
use crate::exchange::MidRate;
use crate::facts::Facts;
use crate::finding::Finding;
use crate::limit::{Group, Limit, LimitSet, Owner};
use crate::period::Calendar;
use crate::place::{Packs, PlaceRules};
use crate::region::{Allowed, Asked, cut};

/// The reference rates of one business day.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReferenceRates(Vec<MidRate>);

impl ReferenceRates {
    /// The rates of the day, one for each pair.
    #[must_use]
    pub const fn new(rates: Vec<MidRate>) -> Self {
        Self(rates)
    }

    /// The value of an amount in another currency.
    ///
    /// # Errors
    /// `RateNotAvailable` if the day has no rate of the pair, so that nothing counts too little.
    pub fn value_in(&self, amount: Money, to: Currency) -> Result<Money, PricingError> {
        let from = amount.currency();
        if from == to {
            return Ok(amount);
        }
        let has_both = |rate: &&MidRate| {
            (rate.base() == from && rate.quote() == to)
                || (rate.base() == to && rate.quote() == from)
        };
        let rate = self
            .0
            .iter()
            .find(has_both)
            .ok_or(PricingRefusal::RateNotAvailable)?;
        rate.value_of(amount)
    }
}

/// Limits that have passed their check, with everything that is needed to apply them.
#[derive(Debug, Clone)]
pub struct LimitRules {
    set: LimitSet,
    packs: Packs,
    calendar: Calendar,
}

impl LimitRules {
    /// Checks the limits of a version: values that fit, one name each, and none less strict than
    /// a limit of a pack that counts the same for the same case.
    ///
    /// # Errors
    /// `WLT-1210` with the case.
    pub fn check(
        set: LimitSet,
        allowed: &[Allowed],
        packs: Packs,
        calendar: Calendar,
    ) -> Result<Self, PricingError> {
        check_limits(&set, allowed, &packs)?;
        Ok(Self {
            set,
            packs,
            calendar,
        })
    }

    /// The version.
    #[must_use]
    pub const fn set(&self) -> &LimitSet {
        &self.set
    }

    pub(crate) const fn packs(&self) -> &Packs {
        &self.packs
    }

    pub(crate) const fn calendar(&self) -> &Calendar {
        &self.calendar
    }

    /// The group for own limits with this name.
    #[expect(
        dead_code,
        reason = "own limits and exceptions of one customer are not stored yet"
    )]
    pub(crate) fn own_group(&self, code: &Code) -> Option<&Group> {
        self.set.own_groups.iter().find(|group| group.code == *code)
    }

    /// The limit of the institution or a product with this name.
    #[expect(
        dead_code,
        reason = "own limits and exceptions of one customer are not stored yet"
    )]
    pub(crate) fn own_limit(&self, code: &Code) -> Option<&Limit> {
        self.set.limits.iter().find(|limit| limit.code == *code)
    }

    /// Refuses a maximum for one customer that is above what a pack allows this customer.
    #[expect(
        dead_code,
        reason = "own limits and exceptions of one customer are not stored yet"
    )]
    pub(crate) fn check_exception(
        &self,
        limit: &Limit,
        maximum: i64,
        facts: &Facts,
        place: &PlaceRules,
    ) -> Result<(), Finding> {
        let raised = Limit {
            maximum: Some(maximum),
            ..limit.clone()
        };
        let of_pack = self
            .packs
            .home_rules()
            .chain([place])
            .flat_map(|rules| &rules.limits);
        let above = of_pack.map(|(_, country)| country).find(|country| {
            country.when.holds(facts) != Truth::No && allows_more(&raised, country)
        });
        match above {
            Some(country) => Err(Finding::AboveCountry {
                limit: limit.code.clone(),
                country: country.code.clone(),
                facts: facts.clone(),
            }),
            None => Ok(()),
        }
    }
}

fn check_limits(set: &LimitSet, allowed: &[Allowed], packs: &Packs) -> Result<(), Finding> {
    let of_country = || {
        packs
            .all()
            .flat_map(|rules| &rules.limits)
            .map(|(_, limit)| limit)
    };
    let is_wrong = |limit: &&Limit| !limit.is_possible() || limit.owner != Owner::Country;
    if let Some(limit) = of_country().find(is_wrong) {
        return Err(Finding::Value(limit.code.clone()));
    }
    let mut names = BTreeSet::new();
    let country_names: BTreeSet<&Code> = of_country().map(|limit| &limit.code).collect();
    for limit in &set.limits {
        if !limit.is_possible() || !matches!(limit.owner, Owner::Institution | Owner::Product) {
            return Err(Finding::Value(limit.code.clone()));
        }
        if !names.insert(&limit.code) || country_names.contains(&limit.code) {
            return Err(Finding::SameCode(limit.code.clone()));
        }
        for country in of_country().filter(|country| allows_more(limit, country)) {
            check_apart(limit, country, allowed)?;
        }
    }
    let mut groups = BTreeSet::new();
    match set
        .own_groups
        .iter()
        .find(|group| !groups.insert(&group.code))
    {
        Some(group) => Err(Finding::SameCode(group.code.clone())),
        None => Ok(()),
    }
}

/// Whether a limit allows more than one of the pack. Both are compared if they count the same
/// thing over the same period and if every movement that the limit counts also counts for the
/// pack; a limit that counts more movements says nothing about those of the pack alone.
fn allows_more(limit: &Limit, country: &Limit) -> bool {
    let is_comparable = limit.measure == country.measure
        && limit.scope == country.scope
        && limit.side == country.side
        && limit.period == country.period
        && limit.currency == country.currency
        && limit.group.lies_in(&country.group);
    let above = |largest| limit.maximum.is_none_or(|maximum| maximum > largest);
    is_comparable && country.maximum.is_some_and(above)
}

/// Refuses two limits if both apply to one case.
fn check_apart(limit: &Limit, country: &Limit, allowed: &[Allowed]) -> Result<(), Finding> {
    let counted = allowed
        .iter()
        .filter(|allowed| limit.group.counts(&allowed.movement_type));
    let asked = [&limit.when, &country.when].map(|when| Asked {
        when,
        instead: None,
    });
    for (_, regions) in markets(counted.map(in_source)) {
        let parts = cut(regions, &asked)?;
        if let Some(part) = parts
            .iter()
            .find(|part| part.holds.iter().all(|holds| *holds))
        {
            return Err(Finding::AboveCountry {
                limit: limit.code.clone(),
                country: country.code.clone(),
                facts: part.region.sample(),
            });
        }
    }
    Ok(())
}
