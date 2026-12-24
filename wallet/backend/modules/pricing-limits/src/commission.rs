// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Commission of agents and partners: one total, divided without losing a unit.

use std::collections::BTreeSet;

use kit_ids::Instant;
use kit_money::{Currency, Money, PositiveMoney, Ppm};

use crate::Code;
use crate::calculate::{Refund, part_of_refund};
use crate::choose::{Market, Need, Rule, arrange, in_source, markets, pick};
use crate::condition::Condition;
use crate::curve::Curve;
use crate::error::PricingError;
use crate::facts::{Facts, NumberField};
use crate::fees::GiveBack;
use crate::finding::{Example, Finding};
use crate::period::Period;
use crate::region::Allowed;
use crate::tariff::{NoPieces, Tariff};

/// Who can receive a commission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Receiver {
    /// The agent.
    Agent,
    /// The assistant of the agent.
    Assistant,
    /// The agent above.
    SuperAgent,
    /// A partner.
    Partner,
}

impl Receiver {
    /// Every receiver.
    pub const ALL: [Self; 4] = [
        Self::Agent,
        Self::Assistant,
        Self::SuperAgent,
        Self::Partner,
    ];

    /// The name in documents and in the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Agent => "agent",
            Self::Assistant => "assistant",
            Self::SuperAgent => "super_agent",
            Self::Partner => "partner",
        }
    }
}

/// From what a commission is calculated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommissionBase {
    /// The amount of the movement.
    Amount,
    /// The charges of the movement without taxes.
    Charges,
}

/// How the receivers of a rule get their parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommissionShares {
    /// One total that is divided by shares of together 100%.
    Divided {
        /// The total.
        total: Tariff,
        /// The receivers in their fixed order; the first ones get the units that are left.
        parts: Vec<(Receiver, Ppm)>,
    },
    /// Each receiver has a value of its own; the total is their sum.
    Each(Vec<(Receiver, Tariff)>),
}

/// One rule of a commission plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommissionRule {
    /// The name.
    pub code: Code,
    /// The currency of the amount and of every value.
    pub currency: Currency,
    /// When it applies.
    pub when: Condition,
    /// From what it is calculated.
    pub base: CommissionBase,
    /// Who gets how much.
    pub shares: CommissionShares,
}

impl Rule for CommissionRule {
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

/// A tax that is kept back from the commission of a receiver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Withholding {
    /// The name.
    pub code: Code,
    /// The receiver whose commission is taxed.
    pub receiver: Receiver,
    /// The share.
    pub share: Ppm,
    /// The account of the tax.
    pub account: Code,
}

/// A commission plan as it comes from the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommissionPlan {
    /// The name.
    pub code: Code,
    /// The version.
    pub version: u32,
    /// The start.
    pub effective_from: Instant,
    /// The rules. A case without a rule earns no commission.
    pub rules: Vec<CommissionRule>,
    /// Taxes that are kept back.
    pub withholding: Vec<Withholding>,
    /// What is taken back when the movement is reversed or refunded.
    pub clawback: GiveBack,
    /// Movements of the same pair and type within this calendar period count as one.
    pub same_pair_within: Option<Period>,
}

/// A plan that has passed its check.
#[derive(Debug, Clone)]
pub struct CheckedCommission {
    plan: CommissionPlan,
    order: Vec<usize>,
}

/// A tax that was kept back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Withheld {
    /// The tax.
    pub code: Code,
    /// How much.
    pub amount: Money,
    /// The account of the tax.
    pub account: Code,
}

/// The commission of one receiver. `gross` is always `net` and everything withheld together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommissionLine {
    /// Who receives it.
    pub receiver: Receiver,
    /// Before tax.
    pub gross: Money,
    /// The taxes.
    pub withheld: Vec<Withheld>,
    /// After tax.
    pub net: Money,
}

/// The commission of a movement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commission {
    /// The plan and its version.
    pub plan: (Code, u32),
    /// The rule that applied.
    pub rule: Code,
    /// The total: the sum of `gross` of all lines.
    pub total: Money,
    /// One line for each receiver that gets something.
    pub lines: Vec<CommissionLine>,
}

/// What earlier movements of the same pair and period have added up to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairSoFar {
    /// Their amounts.
    pub amount: Money,
    /// Their charges.
    pub charges: Money,
    /// The commission that they earned.
    pub commission: Money,
}

/// What a commission is calculated from.
#[derive(Debug, Clone)]
pub struct CommissionRequest<'a> {
    /// The amount of the movement.
    pub amount: PositiveMoney,
    /// Its charges without taxes, in the same currency.
    pub charges: Money,
    /// The facts, without the amount.
    pub facts: &'a Facts,
    /// Earlier movements that count together with this one.
    pub pair: Option<PairSoFar>,
}

impl CommissionRule {
    fn tariffs(&self) -> Vec<&Tariff> {
        match &self.shares {
            CommissionShares::Divided { total, .. } => vec![total],
            CommissionShares::Each(parts) => parts.iter().map(|(_, tariff)| tariff).collect(),
        }
    }

    fn check(&self, may_divide_only: bool) -> Result<(), Finding> {
        let (receivers, is_whole): (Vec<Receiver>, bool) = match &self.shares {
            CommissionShares::Divided { parts, .. } => {
                let shares: Vec<Ppm> = parts.iter().map(|(_, share)| *share).collect();
                let is_whole = Money::new(self.currency, 0)
                    .split_by_shares(&shares)
                    .is_ok();
                (
                    parts.iter().map(|(receiver, _)| *receiver).collect(),
                    is_whole,
                )
            }
            CommissionShares::Each(parts) => (
                parts.iter().map(|(receiver, _)| *receiver).collect(),
                !may_divide_only,
            ),
        };
        let once: BTreeSet<Receiver> = receivers.iter().copied().collect();
        if is_whole && once.len() == receivers.len() {
            Ok(())
        } else {
            Err(Finding::Value(self.code.clone()))
        }
    }

    /// The gross amounts by receiver for a base.
    fn divide(&self, base: Money) -> Result<Vec<(Receiver, Money)>, PricingError> {
        match &self.shares {
            CommissionShares::Divided { total, parts } => split(parts, total.value(base)?),
            CommissionShares::Each(parts) => parts
                .iter()
                .map(|(receiver, tariff)| Ok((*receiver, tariff.value(base)?)))
                .collect(),
        }
    }
}

fn split(parts: &[(Receiver, Ppm)], total: Money) -> Result<Vec<(Receiver, Money)>, PricingError> {
    let shares: Vec<Ppm> = parts.iter().map(|(_, share)| *share).collect();
    let amounts = total.split_by_shares(&shares)?;
    Ok(parts
        .iter()
        .map(|(receiver, _)| *receiver)
        .zip(amounts)
        .collect())
}

impl CheckedCommission {
    /// Checks a plan: at most one rule for every allowed case, shares of together 100%, bands
    /// without gaps, and taxes of at most 100% for each receiver.
    ///
    /// # Errors
    /// `WLT-1210` with an example.
    pub fn check(plan: CommissionPlan, allowed: &[Allowed]) -> Result<Self, PricingError> {
        let joins_pairs = plan.same_pair_within.is_some();
        plan.rules
            .iter()
            .try_for_each(|rule| rule.check(joins_pairs))?;
        if plan.same_pair_within.is_some_and(|period| {
            !matches!(
                period,
                Period::Hour | Period::Day | Period::Week | Period::Month
            )
        }) {
            return Err(Finding::Value(plan.code.clone()).into());
        }
        for receiver in Receiver::ALL {
            let own = plan
                .withholding
                .iter()
                .filter(|tax| tax.receiver == receiver);
            let sum = own
                .map(|tax| tax.share)
                .try_fold(Ppm::ZERO, Ppm::checked_add);
            if sum.is_ok_and(|sum| sum <= Ppm::WHOLE) {
                continue;
            }
            return Err(Finding::Value(plan.code.clone()).into());
        }
        let markets = markets(allowed.iter().map(in_source));
        let arranged = arrange(&plan.rules, markets, Need::AtMostOne)?;
        for case in &arranged.cases {
            let Some(rule) = case.rule.and_then(|place| plan.rules.get(place)) else {
                continue;
            };
            // A sum of several movements, and charges, can be any amount from zero on.
            let range = match (rule.base, joins_pairs) {
                (CommissionBase::Amount, false) => case.region.range(NumberField::Amount),
                _ => (0, case.region.range(NumberField::Amount).1),
            };
            Curve::of(rule.currency, range, rule.tariffs()).map_err(|reason| match reason {
                NoPieces::At(amount) => Finding::Bands {
                    rule: rule.code.clone(),
                    example: Example::at(&case.region, rule.currency, amount).into(),
                },
                NoPieces::Value => Finding::Value(rule.code.clone()),
                NoPieces::Range(error) => Finding::Range(error),
            })?;
        }
        Ok(Self {
            plan,
            order: arranged.order,
        })
    }

    /// The plan.
    #[must_use]
    pub const fn plan(&self) -> &CommissionPlan {
        &self.plan
    }

    /// Calculates the commission of a movement, or nothing if no rule applies. If earlier
    /// movements of the pair count together with this one, the commission is that of the sum less
    /// what they have earned, so that splitting a movement earns nothing more.
    ///
    /// # Errors
    /// `Request` if a fact is missing; `Money` if amounts have different currencies.
    pub fn commission(
        &self,
        request: &CommissionRequest<'_>,
    ) -> Result<Option<Commission>, PricingError> {
        let currency = request.amount.currency();
        let zero = Money::new(currency, 0);
        let nothing = PairSoFar {
            amount: zero,
            charges: zero,
            commission: zero,
        };
        let pair = request.pair.unwrap_or(nothing);
        let amount = pair.amount.checked_add(request.amount.money())?;
        let charges = pair.charges.checked_add(request.charges)?;
        let facts = request
            .facts
            .clone()
            .with_number(NumberField::Amount, amount.minor_units());
        let Some(rule) = pick(&self.plan.rules, &self.order, (currency, None), &facts)? else {
            return Ok(None);
        };
        let base = match rule.base {
            CommissionBase::Amount => amount,
            CommissionBase::Charges => charges,
        };
        let gross = match (&rule.shares, request.pair) {
            (CommissionShares::Divided { total, parts }, Some(_)) => {
                let more = total.value(base)?.checked_sub(pair.commission)?;
                split(parts, Money::new(currency, more.minor_units().max(0)))?
            }
            _ => rule.divide(base)?,
        };
        let mut lines = Vec::new();
        let mut total = zero;
        for (receiver, gross) in gross
            .into_iter()
            .filter(|(_, gross)| gross.minor_units() > 0)
        {
            total = total.checked_add(gross)?;
            lines.push(self.line(receiver, gross)?);
        }
        let plan = (self.plan.code.clone(), self.plan.version);
        Ok(Some(Commission {
            plan,
            rule: rule.code.clone(),
            total,
            lines,
        }))
    }

    /// Keeps the taxes back. Rounding never takes more than the commission.
    fn line(&self, receiver: Receiver, gross: Money) -> Result<CommissionLine, PricingError> {
        let mut net = gross;
        let mut withheld = Vec::new();
        for tax in self
            .plan
            .withholding
            .iter()
            .filter(|tax| tax.receiver == receiver)
        {
            let due = gross
                .percentage(tax.share)?
                .minor_units()
                .min(net.minor_units());
            if due == 0 {
                continue;
            }
            let amount = Money::new(gross.currency(), due);
            net = net.checked_sub(amount)?;
            let account = tax.account.clone();
            withheld.push(Withheld {
                code: tax.code.clone(),
                amount,
                account,
            });
        }
        Ok(CommissionLine {
            receiver,
            gross,
            withheld,
            net,
        })
    }
}

/// What is taken back from the receivers when a movement is refunded or reversed. All parts of a
/// complete refund together are exactly the commission.
///
/// # Errors
/// `Request` if all refunds together are more than the amount.
pub fn take_back(
    lines: &[CommissionLine],
    clawback: GiveBack,
    amount: PositiveMoney,
    refund: &Refund,
) -> Result<Vec<CommissionLine>, PricingError> {
    let mut taken = Vec::new();
    for line in lines {
        let part = |value| part_of_refund(value, clawback, amount, refund);
        let net = part(line.net)?;
        let mut gross = net;
        let mut withheld = Vec::new();
        for tax in &line.withheld {
            let amount = part(tax.amount)?;
            gross = gross.checked_add(amount)?;
            if amount.minor_units() > 0 {
                withheld.push(Withheld {
                    amount,
                    ..tax.clone()
                });
            }
        }
        if gross.minor_units() > 0 {
            taken.push(CommissionLine {
                receiver: line.receiver,
                gross,
                withheld,
                net,
            });
        }
    }
    Ok(taken)
}
