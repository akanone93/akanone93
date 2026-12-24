// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Commission as `movement` books it and takes it back, each in the transaction of the movement.
//! The answer names what to post in the ledger.

use kit_db::{RowId, Tx};
use kit_ids::{Instant, MovementId};
use kit_money::{Currency, Money, PositiveMoney};

use super::{PricingLimits, broken, row};
use crate::Code;
use crate::calculate::Refund;
use crate::commission::{
    CheckedCommission, Commission, CommissionLine, CommissionRequest, PairSoFar, Receiver,
    Withheld, take_back,
};
use crate::error::PricingError;
use crate::facts::Facts;
use crate::fees::GiveBack;
use crate::period::Calendar;
use crate::queries::{
    AddCommission, AddCommissionLines, AddCommissionTaxes, AddReturn, AddReturnLines,
    AddReturnTaxes, CommissionLines, CommissionTaxes, Debts, FindCommission, FindReturn, OpenDebts,
    OpenPairSum, PairSum, ReturnLines, ReturnTaxes, ReturnedBefore,
};

/// A completed movement that earns commission.
#[derive(Debug, Clone)]
pub struct CommissionBooking<'a> {
    /// The movement.
    pub movement: MovementId,
    /// Its type.
    pub movement_type: Code,
    /// Its amount.
    pub amount: PositiveMoney,
    /// Its charges without taxes.
    pub charges: Money,
    /// The facts for the rules of the plan.
    pub facts: &'a Facts,
    /// Who takes each part that a receiver can have.
    pub parties: &'a [(Receiver, Code)],
    /// Sender and receiver together, for a plan that joins movements of a pair.
    pub pair: Option<Code>,
    /// When it completed.
    pub at: Instant,
}

/// What one receiver gets. `line.net` less `to_debt` is paid out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Payable {
    /// Who receives.
    pub party: Code,
    /// The line.
    pub line: CommissionLine,
    /// The part that pays what is owed from earlier returns.
    pub to_debt: Money,
}

/// What is taken back from one receiver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Taken {
    /// From whom.
    pub party: Code,
    /// The line that is given back.
    pub line: CommissionLine,
    /// What the account can give now. The rest of `line.net` is owed.
    pub now: Money,
}

type StoredLine = (String, String, i64, i64, i64);
type StoredTax = (String, String, String, i64);

fn receiver_named(name: &str) -> Result<Receiver, PricingError> {
    let found = Receiver::ALL.into_iter().find(|one| one.as_str() == name);
    found.ok_or_else(|| broken("receiver"))
}

fn line_of(
    currency: Currency,
    (receiver, gross, net): (&str, i64, i64),
    taxes: &[StoredTax],
) -> Result<CommissionLine, PricingError> {
    let withheld = taxes
        .iter()
        .filter(|tax| tax.0 == receiver)
        .map(|(_, code, account, amount)| {
            Ok(Withheld {
                code: Code::parse(code)?,
                amount: Money::new(currency, *amount),
                account: Code::parse(account)?,
            })
        })
        .collect::<Result<_, PricingError>>()?;
    Ok(CommissionLine {
        receiver: receiver_named(receiver)?,
        gross: Money::new(currency, gross),
        withheld,
        net: Money::new(currency, net),
    })
}

/// The taxes of lines as columns: receiver, code, account, amount.
fn tax_columns<'a>(
    lines: impl Iterator<Item = &'a CommissionLine>,
) -> (Vec<&'a str>, Vec<&'a str>, Vec<&'a str>, Vec<i64>) {
    let mut columns = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for line in lines {
        for tax in &line.withheld {
            columns.0.push(line.receiver.as_str());
            columns.1.push(tax.code.as_str());
            columns.2.push(tax.account.as_str());
            columns.3.push(tax.amount.minor_units());
        }
    }
    columns
}

fn policy_text(policy: GiveBack) -> &'static str {
    match policy {
        GiveBack::Full => "full",
        GiveBack::Proportion => "proportion",
        GiveBack::None => "none",
    }
}

fn policy_named(name: &str) -> Result<GiveBack, PricingError> {
    [GiveBack::Full, GiveBack::Proportion, GiveBack::None]
        .into_iter()
        .find(|policy| policy_text(*policy) == name)
        .ok_or_else(|| broken("clawback"))
}

/// The pair, the end of its period and what it has added up to.
type Joined<'a> = Option<(&'a str, i64, PairSoFar)>;

async fn joined<'a>(
    tx: &mut Tx<'_>,
    plan: &CheckedCommission,
    calendar: &Calendar,
    booking: &'a CommissionBooking<'_>,
) -> Result<Joined<'a>, PricingError> {
    let Some(period) = plan.plan().same_pair_within else {
        return Ok(None);
    };
    let refused = PricingError::Request { field: "pair" };
    let pair = booking.pair.as_ref().ok_or(refused.clone())?.as_str();
    let end = calendar.end_of(period, booking.at)?.ok_or(refused)?;
    let end = end.unix_millis();
    let currency = booking.amount.currency();
    let key = (pair, booking.movement_type.as_str(), currency.code(), end);
    tx.run::<OpenPairSum>(key).await?;
    let (amount, charges, commission) = tx
        .optional::<PairSum>(key)
        .await?
        .ok_or_else(|| broken("PairSum"))?;
    let money = |units| Money::new(currency, units);
    let so_far = PairSoFar {
        amount: money(amount),
        charges: money(charges),
        commission: money(commission),
    };
    Ok(Some((pair, end, so_far)))
}

impl PricingLimits {
    /// Books the commission of a completed movement, one line for each receiver, and pays what
    /// a receiver owes first. A repeat gets the same answer. No rule, no commission.
    ///
    /// # Errors
    /// `Request` for a missing receiver or pair; `ChangedMeanwhile` for the same movement with
    /// other content.
    pub async fn book_commission(
        &self,
        tx: &mut Tx<'_>,
        plan: &CheckedCommission,
        calendar: &Calendar,
        booking: &CommissionBooking<'_>,
    ) -> Result<Vec<Payable>, PricingError> {
        let movement = row(booking.movement);
        if let Some(known) = tx.optional::<FindCommission>((movement,)).await? {
            let (movement_type, currency, amount, charges, _) = known;
            let is_same = movement_type == booking.movement_type.as_str()
                && currency == booking.amount.currency().code()
                && amount == booking.amount.minor_units()
                && charges == booking.charges.minor_units();
            if !is_same {
                return Err(PricingError::ChangedMeanwhile);
            }
            return booked(tx, movement, booking.amount.currency()).await;
        }
        let joined = joined(tx, plan, calendar, booking).await?;
        let request = CommissionRequest {
            amount: booking.amount,
            charges: booking.charges,
            facts: booking.facts,
            pair: joined.map(|(_, _, so_far)| so_far),
        };
        let Some(commission) = plan.commission(&request)? else {
            return Ok(Vec::new());
        };
        let policy = plan.plan().clawback;
        add_commission(tx, booking, &commission, policy, joined).await?;
        add_lines(tx, booking, &commission.lines).await?;
        booked(tx, movement, booking.amount.currency()).await
    }

    /// Takes back the commission of a movement, or a part of it, as its plan said when it was
    /// booked. `available` is what the account of each receiver can give now; a receiver that is
    /// not named can give nothing, and everything is owed. A repeat of `return_id` gets the
    /// same answer and takes nothing again.
    ///
    /// # Errors
    /// `Request` for more than the amount of the movement.
    pub async fn take_back_commission(
        &self,
        tx: &mut Tx<'_>,
        return_id: MovementId,
        movement: MovementId,
        given_back: PositiveMoney,
        available: &[(Receiver, i64)],
    ) -> Result<Vec<Taken>, PricingError> {
        let (id, movement) = (row(return_id), row(movement));
        let Some(known) = tx.optional::<FindCommission>((movement,)).await? else {
            return Ok(Vec::new());
        };
        let (_, currency, amount, _, clawback) = known;
        let currency = Currency::parse(&currency).map_err(|_| broken("commissions"))?;
        if given_back.currency() != currency {
            return Err(PricingError::Request { field: "amount" });
        }
        let units = given_back.minor_units();
        if let Some((is_same,)) = tx.optional::<FindReturn>((id, movement, units)).await? {
            if !is_same {
                return Err(PricingError::ChangedMeanwhile);
            }
            return taken(tx, id, currency).await;
        }
        let lines = booked(tx, movement, currency).await?;
        let parties: Vec<&str> = lines.iter().map(|line| line.party.as_str()).collect();
        // Locks the debts before anything is counted, so that two returns follow each other.
        tx.run::<OpenDebts>((&parties, currency.code())).await?;
        let (before,) = tx
            .optional::<ReturnedBefore>((movement,))
            .await?
            .ok_or_else(|| broken("ReturnedBefore"))?;
        let left = amount.checked_sub(before).unwrap_or(0);
        if units > left {
            return Err(PricingError::Request { field: "refund" });
        }
        let refund = Refund {
            before: Money::new(currency, before),
            now: given_back,
        };
        let amount = Money::new(currency, amount)
            .require_positive()
            .map_err(PricingError::from)?;
        let lines: Vec<CommissionLine> = lines.into_iter().map(|payable| payable.line).collect();
        let back = take_back(&lines, policy_named(&clawback)?, amount, &refund)?;
        if tx.run::<AddReturn>((id, movement, units)).await? != 1 {
            return Err(PricingError::ChangedMeanwhile);
        }
        add_return_lines(tx, id, movement, &back, available).await?;
        taken(tx, id, currency).await
    }
}

async fn add_commission(
    tx: &mut Tx<'_>,
    booking: &CommissionBooking<'_>,
    commission: &Commission,
    policy: GiveBack,
    joined: Joined<'_>,
) -> Result<(), PricingError> {
    let added = tx
        .run::<AddCommission>((
            row(booking.movement),
            booking.movement_type.as_str(),
            commission.plan.0.as_str(),
            i64::from(commission.plan.1),
            commission.rule.as_str(),
            booking.amount.currency().code(),
            booking.amount.minor_units(),
            booking.charges.minor_units(),
            commission.total.minor_units(),
            policy_text(policy),
            joined.map(|(pair, ..)| pair),
            joined.map(|(_, end, _)| end),
        ))
        .await?;
    if added == 1 {
        Ok(())
    } else {
        Err(PricingError::ChangedMeanwhile)
    }
}

async fn add_lines(
    tx: &mut Tx<'_>,
    booking: &CommissionBooking<'_>,
    lines: &[CommissionLine],
) -> Result<(), PricingError> {
    let refused = PricingError::Request { field: "parties" };
    let parties = lines
        .iter()
        .map(|line| {
            let found = booking
                .parties
                .iter()
                .find(|(one, _)| *one == line.receiver);
            found.map(|(_, party)| party.as_str())
        })
        .collect::<Option<Vec<&str>>>()
        .ok_or(refused)?;
    let currency = booking.amount.currency().code();
    tx.run::<OpenDebts>((&parties, currency)).await?;
    let mut debts = tx.all::<Debts>((&parties, currency)).await?;
    let (mut receivers, mut gross, mut net, mut paid) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    // The database pays debts in this order: by party, then by receiver.
    let mut ordered: Vec<(&str, &CommissionLine)> = parties.iter().copied().zip(lines).collect();
    ordered.sort_by_key(|(party, line)| (*party, line.receiver.as_str()));
    let mut sorted_parties = Vec::new();
    for (party, line) in ordered {
        let owed = debts.iter_mut().find(|(known, _)| known == party);
        let part = owed.map_or(0, |(_, owed)| {
            let part = line.net.minor_units().min(*owed);
            *owed = owed.saturating_sub(part);
            part
        });
        sorted_parties.push(party);
        receivers.push(line.receiver.as_str());
        gross.push(line.gross.minor_units());
        net.push(line.net.minor_units());
        paid.push(part);
    }
    let movement = row(booking.movement);
    tx.run::<AddCommissionLines>((movement, &receivers, &sorted_parties, &gross, &net, &paid))
        .await?;
    let (receivers, codes, accounts, amounts) = tax_columns(lines.iter());
    tx.run::<AddCommissionTaxes>((movement, &receivers, &codes, &accounts, &amounts))
        .await?;
    Ok(())
}

async fn booked(
    tx: &mut Tx<'_>,
    movement: RowId,
    currency: Currency,
) -> Result<Vec<Payable>, PricingError> {
    let lines: Vec<StoredLine> = tx.all::<CommissionLines>((movement,)).await?;
    let taxes = tx.all::<CommissionTaxes>((movement,)).await?;
    lines
        .iter()
        .map(|(receiver, party, gross, net, paid)| {
            Ok(Payable {
                party: Code::parse(party)?,
                line: line_of(currency, (receiver, *gross, *net), &taxes)?,
                to_debt: Money::new(currency, *paid),
            })
        })
        .collect()
}

async fn add_return_lines(
    tx: &mut Tx<'_>,
    id: RowId,
    movement: RowId,
    back: &[CommissionLine],
    available: &[(Receiver, i64)],
) -> Result<(), PricingError> {
    let mut columns = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for line in back {
        let can = available.iter().find(|(one, _)| *one == line.receiver);
        let net = line.net.minor_units();
        let now = can.map_or(0, |(_, can)| (*can).clamp(0, net));
        columns.0.push(line.receiver.as_str());
        columns.1.push(line.gross.minor_units());
        columns.2.push(net);
        columns.3.push(now);
        columns.4.push(net.saturating_sub(now));
    }
    let (receivers, gross, net, now, owed) = columns;
    tx.run::<AddReturnLines>((id, movement, &receivers, &gross, &net, &now, &owed))
        .await?;
    let (receivers, codes, accounts, amounts) = tax_columns(back.iter());
    tx.run::<AddReturnTaxes>((id, &receivers, &codes, &accounts, &amounts))
        .await?;
    Ok(())
}

async fn taken(tx: &mut Tx<'_>, id: RowId, currency: Currency) -> Result<Vec<Taken>, PricingError> {
    let lines = tx.all::<ReturnLines>((id,)).await?;
    let taxes = tx.all::<ReturnTaxes>((id,)).await?;
    lines
        .iter()
        .map(|(receiver, party, gross, net, now)| {
            Ok(Taken {
                party: Code::parse(party)?,
                line: line_of(currency, (receiver, *gross, *net), &taxes)?,
                now: Money::new(currency, *now),
            })
        })
        .collect()
}
