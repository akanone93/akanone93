// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a movement costs, who pays it, and which tax follows. The order of the steps is fixed:
//! charges, taxes on them, tax on the amount, free movements.

use kit_money::{Money, PositiveMoney, Ppm};

use crate::Code;
use crate::condition::Truth;
use crate::error::{PricingError, PricingRefusal};
use crate::facts::{Facts, NumberField};
use crate::fees::{ChargePayer, CheckedFees, FeeRule, FreeAllowance, GiveBack, Payer};
use crate::place::{Packs, Places, Tax, TaxBase, TaxPayer};

/// The account to which a waived fee is booked if the institution pays a tax on it.
const WAIVED_FEES: &str = "5300";

/// What a line stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineKind {
    /// A charge of the fee rule.
    Fee,
    /// A tax on the charge with this name.
    TaxOnFee {
        /// The charge.
        charge: Code,
        /// The account of the tax.
        account: Code,
    },
    /// A tax on the amount of the movement.
    TaxOnAmount {
        /// The account of the tax.
        account: Code,
    },
}

/// One line of the quote, the receipt and the journal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceLine {
    /// The name of the charge or of the tax.
    pub code: Code,
    /// What it stands for.
    pub kind: LineKind,
    /// Who pays it.
    pub payer: Payer,
    /// How much; always above zero.
    pub amount: Money,
}

/// A charge that a free movement does not pay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaivedCharge {
    /// The name of the charge.
    pub code: Code,
    /// What it would have cost.
    pub amount: Money,
    /// The account to which it is booked, if the institution pays a tax on it.
    pub account: Option<Code>,
}

/// The free movements of a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreeMovements {
    /// The rule that gives them.
    pub rule: Code,
    /// The allowance.
    pub allowance: FreeAllowance,
    /// How many are left before this movement.
    pub left: u32,
}

/// The charges and taxes of a movement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Price {
    /// The amount of the movement.
    pub amount: PositiveMoney,
    /// The schedule, its version and the rule that applied.
    pub schedule: (Code, u32),
    /// The rule that applied.
    pub rule: Code,
    /// Every charge and tax.
    pub lines: Vec<PriceLine>,
    /// Charges that are waived because the movement is free.
    pub waived: Vec<WaivedCharge>,
    /// The free movements, if the rule has any.
    pub free: Option<FreeMovements>,
    /// What is given back when the movement is refunded or reversed.
    pub give_back: GiveBack,
    /// What the source pays: the amount with its charges and taxes.
    pub source_pays: Money,
    /// What is left for the receiver, in the currency of the amount.
    pub receiver_gets: Money,
}

/// What has to be known for a price.
#[derive(Debug, Clone)]
pub struct PriceRequest<'a> {
    /// The amount that is sent.
    pub amount: PositiveMoney,
    /// The facts about the movement, without the amount.
    pub facts: &'a Facts,
    /// The places of the movement.
    pub places: &'a Places,
    /// How many movements of the period are used, for a rule with free ones.
    pub free_used: u32,
}

/// Calculates the price of a movement. The same request with the same versions always gives the
/// same lines.
///
/// # Errors
/// `NoFeeRule` if no rule applies or if the receiver would get nothing; `Request` if a fact is
/// missing that a rule asks for.
pub fn price(
    fees: &CheckedFees,
    packs: &Packs,
    request: &PriceRequest<'_>,
) -> Result<Price, PricingError> {
    let amount = request.amount.money();
    let facts = request
        .facts
        .clone()
        .with_number(NumberField::Amount, amount.minor_units());
    let rule = fees.rule(amount.currency(), &facts)?;
    let taxes = packs.taxes(request.places)?;
    let taxes = due(&taxes, &facts)?;
    let free = rule.free.map(|allowance| FreeMovements {
        rule: rule.code.clone(),
        allowance,
        left: allowance.count.saturating_sub(request.free_used),
    });
    let mut lines = Vec::new();
    let mut waived = Vec::new();
    match free.as_ref().filter(|free| free.left > 0) {
        Some(free) => waive(rule, amount, &taxes, free, &mut waived, &mut lines)?,
        None => charge(rule, amount, &taxes, &mut lines)?,
    }
    tax_amount(amount, &taxes, &mut lines)?;
    lines.retain(|line| line.amount.minor_units() != 0);
    let source_pays = total(&lines, Payer::Source, amount)?.checked_add(amount)?;
    let receiver_gets = amount.checked_sub(total(&lines, Payer::Receiver, amount)?)?;
    if receiver_gets.minor_units() <= 0 {
        return Err(PricingRefusal::NoFeeRule.into());
    }
    let schedule = fees.schedule();
    Ok(Price {
        amount: request.amount,
        schedule: (schedule.code.clone(), schedule.version),
        rule: rule.code.clone(),
        lines,
        waived,
        free,
        give_back: rule.give_back,
        source_pays,
        receiver_gets,
    })
}

/// The sum of the lines of one payer.
fn total(lines: &[PriceLine], payer: Payer, like: Money) -> Result<Money, PricingError> {
    let mut own = lines.iter().filter(|line| line.payer == payer);
    let zero = Money::new(like.currency(), 0);
    Ok(own.try_fold(zero, |sum, line| sum.checked_add(line.amount))?)
}

/// The taxes whose condition holds.
fn due<'t>(taxes: &[&'t Tax], facts: &Facts) -> Result<Vec<&'t Tax>, PricingError> {
    let mut due = Vec::new();
    for tax in taxes {
        match tax.when.holds(facts) {
            Truth::Yes => due.push(*tax),
            Truth::No => {}
            Truth::Unknown => return Err(PricingError::Request { field: "facts" }),
        }
    }
    Ok(due)
}

/// The parts of a charge by payer; together they are the charge.
fn by_payer(payer: &ChargePayer, whole: Money) -> Result<Vec<(Payer, Money)>, PricingError> {
    match payer {
        ChargePayer::One(payer) => Ok(vec![(*payer, whole)]),
        ChargePayer::Divided(parts) => {
            let shares: Vec<Ppm> = parts.iter().map(|(_, share)| *share).collect();
            let amounts = whole.split_by_shares(&shares)?;
            Ok(parts.iter().map(|(payer, _)| *payer).zip(amounts).collect())
        }
    }
}

fn charge(
    rule: &FeeRule,
    amount: Money,
    taxes: &[&Tax],
    lines: &mut Vec<PriceLine>,
) -> Result<(), PricingError> {
    for charge in &rule.charges {
        let whole = charge.tariff.value(amount)?;
        let code = &charge.code;
        for (payer, amount) in by_payer(&charge.payer, whole)? {
            lines.push(PriceLine {
                code: code.clone(),
                kind: LineKind::Fee,
                payer,
                amount,
            });
        }
        tax_fee(
            code,
            whole,
            taxes,
            |tax, due| tax_payers(tax, &charge.payer, due),
            lines,
        )?;
    }
    Ok(())
}

/// A tax on a fee is rounded once for the whole charge and then divided like the charge.
fn tax_payers(
    tax: &Tax,
    payer: &ChargePayer,
    due: Money,
) -> Result<Vec<(Payer, Money)>, PricingError> {
    match tax.payer {
        TaxPayer::Party(payer) => Ok(vec![(payer, due)]),
        TaxPayer::PayerOfFee => by_payer(payer, due),
    }
}

fn tax_fee(
    charge: &Code,
    whole: Money,
    taxes: &[&Tax],
    payers: impl Fn(&Tax, Money) -> Result<Vec<(Payer, Money)>, PricingError>,
    lines: &mut Vec<PriceLine>,
) -> Result<(), PricingError> {
    for tax in taxes.iter().filter(|tax| tax.base == TaxBase::Fee) {
        for (payer, amount) in payers(tax, tax.on(whole)?)? {
            let kind = LineKind::TaxOnFee {
                charge: charge.clone(),
                account: tax.account.clone(),
            };
            lines.push(PriceLine {
                code: tax.code.clone(),
                kind,
                payer,
                amount,
            });
        }
    }
    Ok(())
}

/// A free movement pays no charge. If the institution pays the tax on what was waived, both are
/// booked at its cost.
fn waive(
    rule: &FeeRule,
    amount: Money,
    taxes: &[&Tax],
    free: &FreeMovements,
    waived: &mut Vec<WaivedCharge>,
    lines: &mut Vec<PriceLine>,
) -> Result<(), PricingError> {
    let pays_tax =
        free.allowance.institution_pays_tax && taxes.iter().any(|tax| tax.base == TaxBase::Fee);
    let account = if pays_tax {
        Some(Code::parse(WAIVED_FEES)?)
    } else {
        None
    };
    for charge in &rule.charges {
        let whole = charge.tariff.value(amount)?;
        if whole.minor_units() == 0 {
            continue;
        }
        let account = account.clone();
        waived.push(WaivedCharge {
            code: charge.code.clone(),
            amount: whole,
            account,
        });
        if pays_tax {
            let institution = |_: &Tax, due| Ok(vec![(Payer::Institution, due)]);
            tax_fee(&charge.code, whole, taxes, institution, lines)?;
        }
    }
    Ok(())
}

fn tax_amount(
    amount: Money,
    taxes: &[&Tax],
    lines: &mut Vec<PriceLine>,
) -> Result<(), PricingError> {
    for tax in taxes.iter().filter(|tax| tax.base == TaxBase::Amount) {
        // A tax on the amount never names the payer of a fee; the check of the packs refuses it.
        let TaxPayer::Party(payer) = tax.payer else {
            return Err(PricingError::Request { field: "taxes" });
        };
        let kind = LineKind::TaxOnAmount {
            account: tax.account.clone(),
        };
        lines.push(PriceLine {
            code: tax.code.clone(),
            kind,
            payer,
            amount: tax.on(amount)?,
        });
    }
    Ok(())
}

/// The part of a value that belongs to the refunds up to now and this one, less what the earlier
/// ones have given back. So the parts of a complete refund are exactly the value.
pub(crate) fn part_of_refund(
    value: Money,
    policy: GiveBack,
    amount: PositiveMoney,
    refund: &Refund,
) -> Result<Money, PricingError> {
    let before = refund.before.minor_units();
    let after = refund.before.checked_add(refund.now.money())?;
    if before < 0 || after.checked_cmp(amount.money())?.is_gt() {
        return Err(PricingError::Request { field: "refund" });
    }
    let whole = u128::from(amount.minor_units().unsigned_abs());
    let whole =
        std::num::NonZeroU128::new(whole).ok_or(PricingError::Request { field: "amount" })?;
    let up_to = |part: i64| {
        let product = i128::from(value.minor_units()).checked_mul(i128::from(part));
        let product = product.ok_or(kit_money::MoneyError::Overflow)?;
        Money::from_fraction(value.currency(), product, whole)
    };
    match policy {
        GiveBack::Full if before == 0 => Ok(value),
        GiveBack::Full | GiveBack::None => Ok(Money::new(value.currency(), 0)),
        GiveBack::Proportion => Ok(up_to(after.minor_units())?.checked_sub(up_to(before)?)?),
    }
}

/// A refund of a movement or a part of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refund {
    /// The part of the amount that earlier refunds have given back.
    pub before: Money,
    /// The part of the amount that is given back now. A reversal gives back all.
    pub now: PositiveMoney,
}

/// The lines that are given back with a refund. A tax follows its fee.
///
/// # Errors
/// `Request` if all refunds together are more than the amount.
pub fn give_back(price: &Price, refund: &Refund) -> Result<Vec<PriceLine>, PricingError> {
    let mut lines = Vec::new();
    for line in &price.lines {
        let amount = part_of_refund(line.amount, price.give_back, price.amount, refund)?;
        if amount.minor_units() != 0 {
            lines.push(PriceLine {
                amount,
                ..line.clone()
            });
        }
    }
    Ok(lines)
}
