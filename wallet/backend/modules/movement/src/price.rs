// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a price adds up to, and what the limits are asked for a payment.

use kit_contract::Code;
use kit_ids::Instant;
use kit_money::Money;
use pricing_limits::{CodeField, Effect, Facts, LimitRequest, LimitSide, LineKind, Payer, Price};

use crate::MovementError;
use crate::engine::{Fault, Receiver};
use crate::ports::WalletFacts;

/// The sums of a price: fees and taxes of both payers.
pub(crate) struct Sums {
    pub(crate) fee: Money,
    pub(crate) tax: Money,
}

/// Fails for what the engine cannot post: a charge that the institution pays, a free movement
/// whose count nobody keeps here, a tax on another account, or a charge of a type without it.
pub(crate) fn sums(
    price: &Price,
    definition: &crate::definitions::Definition,
) -> Result<Sums, Fault> {
    use crate::definitions::Amount;
    if price.free.is_some() {
        return Err(MovementError::TypeNotAvailable.into());
    }
    let zero = Money::new(price.source_pays.currency(), 0);
    let (mut fee, mut tax) = (zero, zero);
    for line in &price.lines {
        match (&line.kind, line.payer) {
            (_, Payer::Institution) => return Err(invalid_definition()),
            (LineKind::Fee, _) => fee = fee.checked_add(line.amount)?,
            (LineKind::TaxOnFee { account, .. } | LineKind::TaxOnAmount { account }, _)
                if account.as_str() == "2500" =>
            {
                tax = tax.checked_add(line.amount)?;
            }
            _ => return Err(invalid_definition()),
        }
    }
    let booked = definition.postings.iter().chain(definition.reserve);
    let has = |amount| booked.clone().any(|line| line.amount == amount);
    if (fee.minor_units() != 0 && !has(Amount::Fee))
        || (tax.minor_units() != 0 && !has(Amount::Tax))
    {
        return Err(invalid_definition());
    }
    Ok(Sums { fee, tax })
}

fn invalid_definition() -> Fault {
    MovementError::DefinitionInvalid {
        amounts: Vec::new(),
    }
    .into()
}

/// The request for limits of a payment between two customers.
pub(crate) fn limit_request(
    movement_type: &Code,
    at: Instant,
    (sent, received): (Money, Money),
    from: &WalletFacts,
    to: &Receiver,
    (plus, counter): (bool, bool),
) -> Result<LimitRequest, Fault> {
    let positive = |money: Money| money.require_positive();
    let named = pricing_code(movement_type.as_str())?;
    let side = |limits: &LimitSide, pays: bool| -> Result<LimitSide, Fault> {
        let mut side = limits.clone();
        side.facts = seated(side.facts, named.clone(), counter.then_some(pays))?;
        Ok(side)
    };
    Ok(LimitRequest {
        movement_type: named.clone(),
        at,
        sent: positive(sent)?,
        received: positive(received)?,
        source: Some(side(&from.limits, true)?),
        receiver: to
            .limits
            .as_ref()
            .map(|limits| side(limits, false))
            .transpose()?,
        receiver_approves: to.limits.is_some() && from.owner == to.owner,
        counterparty: Some(pricing_code(&to.counterparty)?),
        fulfilled: plus.then_some(Effect::ApproveMore).into_iter().collect(),
        free: None,
    })
}

pub(crate) fn pricing_code(code: &str) -> Result<pricing_limits::Code, Fault> {
    Ok(pricing_limits::Code::parse(code)?)
}

/// The facts that the engine knows itself and takes from nobody else. `counter` says for a
/// service at an outlet whether this side pays; the side of the float is that of the agent.
pub(crate) fn seated(
    facts: Facts,
    movement_type: pricing_limits::Code,
    counter: Option<bool>,
) -> Result<Facts, Fault> {
    let kind = movement_type.as_str();
    let float = counter.is_some_and(|pays| {
        if pays {
            crate::counter::from_float(kind)
        } else {
            crate::counter::into_float(kind)
        }
    });
    let channel = if counter.is_some() { "outlet" } else { "app" };
    let role = if float { "agent" } else { "customer" };
    let (channel, role) = (pricing_code(channel)?, pricing_code(role)?);
    Ok(facts
        .with(CodeField::MovementType, movement_type)
        .with(CodeField::Channel, channel)
        .with(CodeField::Role, role))
}
