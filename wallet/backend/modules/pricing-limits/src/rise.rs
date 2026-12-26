// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every rise that a customer pays (PRL-052, the stricter reading): a new or higher charge of
//! any kind, fewer free movements and a higher exchange margin.

use kit_money::Ppm;

use crate::choose::{Rule, markets};
use crate::curve::Curve;
use crate::exchange::{CheckedMargins, MarginRule};
use crate::facts::NumberField;
use crate::fees::{Charge, ChargePayer, CheckedFees, FeeRule, Payer};
use crate::finding::{Example, Finding};
use crate::region::{Asked, Region, cut};

/// The share of a charge that one party pays.
fn share(charge: &Charge, of: Payer) -> Ppm {
    match &charge.payer {
        ChargePayer::One(payer) if *payer == of => Ppm::WHOLE,
        ChargePayer::One(_) => Ppm::ZERO,
        ChargePayer::Divided(parts) => parts
            .iter()
            .find(|(payer, _)| *payer == of)
            .map_or(Ppm::ZERO, |(_, share)| *share),
    }
}

/// Whether one charge of `new`, or a lost free movement, costs a customer more than under `old`.
fn costs_more(new: &FeeRule, old: &FeeRule, region: &Region) -> Result<bool, Finding> {
    let free = |rule: &FeeRule| rule.free.map_or((0, None), |f| (f.count, Some(f.period)));
    let ((count, period), (before, was)) = (free(new), free(old));
    if count < before || (before > 0 && period != was) {
        return Ok(true);
    }
    let range = region.range(NumberField::Amount);
    let curve = |rule: &FeeRule, charge: Option<&Charge>| {
        Curve::of(rule.currency, range, charge.into_iter().map(|c| &c.tariff))
            .map_err(|_| Finding::Value(rule.code.clone()))
    };
    for charge in &new.charges {
        let earlier = old.charges.iter().find(|c| c.code == charge.code);
        for payer in [Payer::Source, Payer::Receiver] {
            let now = share(charge, payer);
            if now == Ppm::ZERO {
                continue;
            }
            let then = earlier.map_or(Ppm::ZERO, |c| share(c, payer));
            // A higher share is a rise wherever the charge costs anything at all.
            let against = if now > then { None } else { earlier };
            if curve(new, Some(charge))?
                .exceeds(&curve(old, against)?)?
                .is_some()
            {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

impl CheckedFees {
    /// A case in which a customer pays more than under an earlier version, even where the total
    /// of all charges does not rise. Cases that were not allowed before do not count.
    ///
    /// # Errors
    /// `TooManyCases` if both together distinguish too many cases.
    pub fn first_charge_rise(&self, before: &Self) -> Result<Option<Box<Example>>, Finding> {
        let allowed = self.allowed.iter().map(|a| ((a.currency, None), a));
        for (market, regions) in markets(allowed) {
            let (new, old) = (self.ordered(market), before.ordered(market));
            let asked: Vec<Asked<'_>> = new
                .iter()
                .chain(&old)
                .map(|rule| Asked {
                    when: &rule.when,
                    instead: None,
                })
                .collect();
            for part in cut(regions, &asked)? {
                let (mine, theirs) = part.holds.split_at(new.len().min(part.holds.len()));
                let first = |rules: &[&FeeRule], holds: &[bool]| {
                    let found = rules.iter().zip(holds).find(|(_, holds)| **holds);
                    found.map(|(rule, _)| (*rule).clone())
                };
                let (Some(one), Some(other)) = (first(&new, mine), first(&old, theirs)) else {
                    continue;
                };
                if costs_more(&one, &other, &part.region)? {
                    let amount = part.region.range(NumberField::Amount).1;
                    return Ok(Some(Example::at(&part.region, market.0, amount).into()));
                }
            }
        }
        Ok(None)
    }
}

impl CheckedMargins {
    /// Whether any exchange that was possible before now has a higher margin.
    ///
    /// # Errors
    /// `TooManyCases` if both together distinguish too many cases.
    pub fn rises(&self, before: &Self, allowed: &[crate::Allowed]) -> Result<bool, Finding> {
        let exchanges = allowed.iter().filter_map(|a| {
            let to = a.received_currency.filter(|to| *to != a.currency)?;
            Some(((a.currency, Some(to)), a))
        });
        for (market, regions) in markets(exchanges) {
            let ordered = |set: &Self| -> Vec<MarginRule> {
                let rules = set.order.iter().filter_map(|at| set.set.rules.get(*at));
                rules.filter(|r| r.market() == market).cloned().collect()
            };
            let (new, old) = (ordered(self), ordered(before));
            let asked: Vec<Asked<'_>> = new
                .iter()
                .chain(&old)
                .map(|rule| Asked {
                    when: &rule.when,
                    instead: None,
                })
                .collect();
            for part in cut(regions, &asked)? {
                let (mine, theirs) = part.holds.split_at(new.len().min(part.holds.len()));
                let first = |rules: &[MarginRule], holds: &[bool]| {
                    let found = rules.iter().zip(holds).find(|(_, holds)| **holds);
                    found.map(|(rule, _)| rule.margin)
                };
                let pair: (Option<Ppm>, Option<Ppm>) = (first(&new, mine), first(&old, theirs));
                if let (Some(now), Some(then)) = pair
                    && now > then
                {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}
