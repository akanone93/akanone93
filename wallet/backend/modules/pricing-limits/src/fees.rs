// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Fee schedules and their check.

use std::collections::BTreeSet;

use kit_ids::Instant;
use kit_money::{Currency, Money, Ppm};

use crate::Code;
use crate::choose::{Case, Market, Need, Rule, arrange, in_source, markets, pick};
use crate::condition::Condition;
use crate::curve::Curve;
use crate::error::PricingFault;
use crate::facts::{CodeField, Facts, NumberField};
use crate::finding::{Example, Finding};
use crate::period::Period;
use crate::place::Packs;
use crate::region::{Allowed, Asked, Region, cut};
use crate::tariff::{NoPieces, Tariff};

/// Who bears a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Payer {
    /// The sender.
    Source,
    /// The receiver, from the amount.
    Receiver,
    /// The institution.
    Institution,
}

/// Who pays a charge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChargePayer {
    /// One party.
    One(Payer),
    /// Several parties by shares that add up to 100%.
    Divided(Vec<(Payer, Ppm)>),
}

/// One charge of a fee rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Charge {
    /// The name of the charge.
    pub code: Code,
    /// How much it is.
    pub tariff: Tariff,
    /// Who pays it.
    pub payer: ChargePayer,
}

/// Movements that are free in each period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FreeAllowance {
    /// How many.
    pub count: u32,
    /// The period.
    pub period: Period,
    /// Whether the institution pays the tax on the waived fee.
    pub institution_pays_tax: bool,
}

/// What happens with the fee when the movement is refunded or reversed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GiveBack {
    /// All of it, with the first refund.
    Full,
    /// In proportion to the refunded part of the amount.
    Proportion,
    /// Nothing.
    None,
}

/// One rule of a schedule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeeRule {
    /// The name of the rule.
    pub code: Code,
    /// The currency of the amount and of every value in the rule.
    pub currency: Currency,
    /// When it applies.
    pub when: Condition,
    /// The charges; none means that the movement is free.
    pub charges: Vec<Charge>,
    /// Movements without a fee in each period.
    pub free: Option<FreeAllowance>,
    /// What is given back.
    pub give_back: GiveBack,
}

impl Rule for FeeRule {
    fn code(&self) -> &Code {
        &self.code
    }

    fn when(&self) -> &Condition {
        &self.when
    }

    fn market(&self) -> Market {
        (self.currency, None)
    }
}

/// A day of notice: 24 hours, whatever the clocks of a place do.
const DAY_MILLIS: i64 = 86_400_000;

/// A fee schedule as it comes from the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeeSchedule {
    /// The name of the schedule.
    pub code: Code,
    /// Its version.
    pub version: u32,
    /// Its start; the version before ends then.
    pub effective_from: Instant,
    /// Its rules.
    pub rules: Vec<FeeRule>,
}

/// A schedule that has passed every check against the products and the packs.
#[derive(Debug, Clone)]
pub struct CheckedFees {
    schedule: FeeSchedule,
    order: Vec<usize>,
    pub(crate) allowed: Vec<Allowed>,
}

impl PartialEq for CheckedFees {
    fn eq(&self, other: &Self) -> bool {
        self.schedule == other.schedule && self.allowed == other.allowed
    }
}

/// The charges of a rule that a customer pays at least partly.
fn paid_by_people(rule: &FeeRule) -> impl Iterator<Item = &Tariff> {
    let is_paid = |charge: &&Charge| match &charge.payer {
        ChargePayer::One(payer) => *payer != Payer::Institution,
        ChargePayer::Divided(parts) => parts
            .iter()
            .any(|(payer, share)| *payer != Payer::Institution && *share > Ppm::ZERO),
    };
    rule.charges
        .iter()
        .filter(is_paid)
        .map(|charge| &charge.tariff)
}

/// What a rule costs in a region. Bands that do not fit are found here.
fn curve(rule: &FeeRule, region: &Region) -> Result<Curve, Finding> {
    let range = region.range(NumberField::Amount);
    curve_of(rule, region, range, paid_by_people(rule))
}

fn curve_of<'t>(
    rule: &FeeRule,
    region: &Region,
    range: (i64, i64),
    tariffs: impl Iterator<Item = &'t Tariff>,
) -> Result<Curve, Finding> {
    Curve::of(rule.currency, range, tariffs).map_err(|reason| match reason {
        NoPieces::At(amount) => Finding::Bands {
            rule: rule.code.clone(),
            example: Example::at(region, rule.currency, amount).into(),
        },
        NoPieces::Value => Finding::Value(rule.code.clone()),
        NoPieces::Range(error) => Finding::Range(error),
    })
}

fn check_rule(rule: &FeeRule) -> Result<(), Finding> {
    let mut names = BTreeSet::new();
    for charge in &rule.charges {
        if !names.insert(&charge.code) {
            return Err(Finding::SameCode(charge.code.clone()));
        }
        if let ChargePayer::Divided(parts) = &charge.payer {
            let mut payers = BTreeSet::new();
            let shares: Vec<Ppm> = parts.iter().map(|(_, share)| *share).collect();
            let is_whole = Money::new(rule.currency, 0)
                .split_by_shares(&shares)
                .is_ok();
            if !is_whole || !parts.iter().all(|(payer, _)| payers.insert(*payer)) {
                return Err(Finding::Value(rule.code.clone()));
            }
        }
    }
    Ok(())
}

impl CheckedFees {
    /// Checks a schedule: exactly one rule for every allowed case, bands without gaps, no fee
    /// above the law of any place, no movement dearer than the one that it may not exceed, and a
    /// tax in every currency in which one can be due.
    ///
    /// # Errors
    /// `WLT-1210` with an example.
    pub fn check(
        schedule: FeeSchedule,
        allowed: &[Allowed],
        packs: &Packs,
    ) -> Result<Self, PricingFault> {
        schedule.rules.iter().try_for_each(check_rule)?;
        let arranged = arrange(
            &schedule.rules,
            markets(allowed.iter().map(in_source)),
            Need::One,
        )?;
        for case in &arranged.cases {
            check_case(&schedule, case, packs)?;
        }
        check_taxes(allowed, packs)?;
        let checked = Self {
            schedule,
            order: arranged.order,
            allowed: allowed.to_vec(),
        };
        for (dear, cheap) in packs.home_rules().flat_map(|rules| &rules.fees_not_above) {
            checked.check_not_above(dear, cheap)?;
        }
        Ok(checked)
    }

    /// The schedule.
    #[must_use]
    pub const fn schedule(&self) -> &FeeSchedule {
        &self.schedule
    }

    /// The rule that applies to these facts, which hold the amount.
    ///
    /// # Errors
    /// `NoFeeRule` for a case that no product allows, `Request` if a fact is missing.
    pub(crate) fn rule(&self, currency: Currency, facts: &Facts) -> Result<&FeeRule, PricingFault> {
        let none = || PricingFault::from(crate::PricingRefusal::NoFeeRule);
        let is_allowed = |allowed: &&Allowed| allowed.currency == currency && allowed.covers(facts);
        self.allowed.iter().find(is_allowed).ok_or_else(none)?;
        pick(&self.schedule.rules, &self.order, (currency, None), facts)?.ok_or_else(none)
    }

    pub(crate) fn ordered(&self, market: Market) -> Vec<&FeeRule> {
        let ordered = self
            .order
            .iter()
            .filter_map(|place| self.schedule.rules.get(*place));
        ordered.filter(|rule| rule.market() == market).collect()
    }

    fn check_not_above(&self, dear: &Code, cheap: &Code) -> Result<(), Finding> {
        let of_type: Vec<Allowed> = self
            .allowed
            .iter()
            .filter(|allowed| allowed.movement_type == *dear)
            .cloned()
            .collect();
        let found = first_dearer(&of_type, (self, None), (self, Some(cheap)))?;
        found.map_or(Ok(()), |(example, fee, other_fee)| {
            Err(Finding::FeeAboveOther {
                example,
                fee,
                other: cheap.clone(),
                other_fee,
            })
        })
    }

    /// A case in which these fees are higher than those of an earlier version, if there is any.
    /// Cases that were not allowed before do not count.
    ///
    /// # Errors
    /// `TooManyCases` if both together distinguish too many cases.
    pub fn first_increase(&self, before: &Self) -> Result<Option<Box<Example>>, Finding> {
        let found = first_dearer(&self.allowed, (self, None), (before, None))?;
        Ok(found.map(|(example, _, _)| example))
    }

    /// Refuses a start that gives less notice of a fee increase than a served place asks for.
    /// `known_at` is the time from which customers can be informed.
    ///
    /// # Errors
    /// `NoticeTooShort` with a case in which the fee rises; `TooManyCases` as for the
    /// comparison.
    pub fn check_notice(
        &self,
        before: &Self,
        packs: &Packs,
        known_at: Instant,
    ) -> Result<(), Finding> {
        let days = packs.increase_notice_days();
        if days == 0 {
            return Ok(());
        }
        let notice = i64::from(days).saturating_mul(DAY_MILLIS);
        let start = self.schedule.effective_from.unix_millis();
        if start >= known_at.unix_millis().saturating_add(notice) {
            return Ok(());
        }
        let total = self.first_increase(before)?;
        match total.map_or_else(|| self.first_charge_rise(before), |found| Ok(Some(found)))? {
            Some(example) => Err(Finding::NoticeTooShort { example, days }),
            None => Ok(()),
        }
    }
}

/// A case, the fee of the left side and the lower fee of the right side.
type Dearer = (Box<Example>, Money, Money);

/// The first rule that holds, in the order in which rules are asked.
fn first<'r>(rules: &[&'r FeeRule], holds: &[bool]) -> Option<&'r FeeRule> {
    rules
        .iter()
        .zip(holds)
        .find(|(_, holds)| **holds)
        .map(|(rule, _)| *rule)
}

/// The first allowed case in which the left schedule costs more than the right one. The right
/// one can be asked for another type of movement.
fn first_dearer(
    allowed: &[Allowed],
    left: (&CheckedFees, Option<&Code>),
    right: (&CheckedFees, Option<&Code>),
) -> Result<Option<Dearer>, Finding> {
    for (market, regions) in markets(allowed.iter().map(in_source)) {
        let (left_rules, right_rules) = (left.0.ordered(market), right.0.ordered(market));
        let mut asked: Vec<Asked<'_>> = left_rules
            .iter()
            .map(|rule| Asked {
                when: &rule.when,
                instead: left.1,
            })
            .collect();
        asked.extend(right_rules.iter().map(|rule| Asked {
            when: &rule.when,
            instead: right.1,
        }));
        for part in cut(regions, &asked)? {
            let (mine, theirs) = part.holds.split_at(left_rules.len().min(part.holds.len()));
            let (Some(one), Some(other)) = (first(&left_rules, mine), first(&right_rules, theirs))
            else {
                continue;
            };
            let (one, other) = (curve(one, &part.region)?, curve(other, &part.region)?);
            if let Some(found) = one.exceeds(&other)? {
                let example = Example::at(&part.region, market.0, found.amount).into();
                return Ok(Some((example, found.left, found.right)));
            }
        }
    }
    Ok(None)
}

/// The bands of every charge fit, and no fee is above the law of any place.
fn check_case(schedule: &FeeSchedule, case: &Case, packs: &Packs) -> Result<(), Finding> {
    let Some(rule) = case.rule.and_then(|place| schedule.rules.get(place)) else {
        return Ok(());
    };
    let range = case.region.range(NumberField::Amount);
    curve_of(
        rule,
        &case.region,
        range,
        rule.charges.iter().map(|charge| &charge.tariff),
    )?;
    let types = case.region.sample();
    let maxima = packs
        .home_rules()
        .flat_map(|rules| &rules.fees_max)
        .filter(|maximum| {
            maximum.largest.currency() == case.market.0
                && types.code(CodeField::MovementType) == Some(&maximum.movement_type)
        });
    for maximum in maxima {
        let band = (
            range.0.max(maximum.amounts.0),
            range.1.min(maximum.amounts.1),
        );
        if band.0 > band.1 {
            continue;
        }
        let fee = curve_of(rule, &case.region, band, paid_by_people(rule))?;
        if let Some((amount, fee)) = fee.above(maximum.largest.minor_units())? {
            let example = Example::at(&case.region, case.market.0, amount).into();
            return Err(Finding::FeeAboveLaw {
                example,
                fee,
                largest: maximum.largest,
            });
        }
    }
    Ok(())
}

/// A tax that names an amount must name it in every currency in which it can be due.
fn check_taxes(allowed: &[Allowed], packs: &Packs) -> Result<(), Finding> {
    for tax in packs.all().flat_map(|rules| &rules.taxes) {
        let missing = allowed
            .iter()
            .filter(|allowed| !tax.is_complete_in(allowed.currency));
        for (market, regions) in markets(missing.map(in_source)) {
            let parts = cut(
                regions,
                &[Asked {
                    when: &tax.when,
                    instead: None,
                }],
            )?;
            if parts.iter().any(|part| part.holds.contains(&true)) {
                return Err(Finding::TaxWithoutCurrency {
                    tax: tax.code.clone(),
                    currency: market.0,
                });
            }
        }
    }
    Ok(())
}
