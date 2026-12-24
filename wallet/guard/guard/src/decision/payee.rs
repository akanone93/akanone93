// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The facts of a payment as the guard knows them, with what only the person has said, and the
//! comparison of the name with the word of the connector (`contracts/proofs.md` §8.2).

use std::collections::{BTreeMap, BTreeSet};

use proofs::{
    Content, Date, Destination, Exchange, Hash, Label, Match, Money, MovementType, Name, NameCheck,
    Payee, PayeeName, PayeeSeen, Payment, Rate, RowKey, RowValue, Seen, Step, Text, Word,
};

use super::order::Order;
use crate::home::Desk;
use crate::refusal::GuardError;
use crate::request::Confirmation;
use crate::time::day_of;

/// What the register holds beside a destination: the short code or number that people see, and for
/// a card its holder.
#[derive(Clone)]
pub struct Labelled {
    /// Who may act for it: the holder of a card, the people of an outlet.
    pub persons: BTreeSet<String>,
    /// The short code or number that people see.
    pub label: Label,
}

/// Labels by the ID they belong to.
pub type Labels = BTreeMap<String, Labelled>;

/// The name under which the register of labels knows a destination; none if its machine form says
/// everything.
pub(crate) fn labelled(to: &Destination) -> Option<String> {
    match to {
        Destination::Merchant(_, till) => Some(till.write()),
        Destination::Agent(agent) => Some(agent.write()),
        Destination::Biller(biller, _) => Some(biller.write()),
        Destination::Partner(partner, _) => Some(partner.write()),
        Destination::Card(card) => Some(format!("card:{}", card.write())),
        Destination::Phone(_)
        | Destination::Number(_)
        | Destination::Held(_)
        | Destination::Origin(_)
        | Destination::Bank(..)
        | Destination::Wallet(..) => None,
    }
}

/// The payee as the person must have seen it. A label that the register does not have is refused:
/// the one in the request proves nothing.
pub(crate) fn payee(to: &Destination, labels: &Labels) -> Result<Payee, GuardError> {
    let label = match labelled(to) {
        None => None,
        Some(name) => Some(labels.get(&name).ok_or(GuardError::EvidenceInvalid)?),
    };
    let label = label.map(|known| known.label.clone());
    Payee::new(to.clone(), label).map_err(|_| GuardError::EvidenceInvalid)
}

/// The value of a row, read as the type that its place has. Another type is another content.
fn word<T: Word>(content: &Content, key: RowKey) -> Result<Option<T>, GuardError> {
    let read = |value: &RowValue| T::read(&value.write()).map_err(|_| GuardError::ContentDiffers);
    content.row(key).map(read).transpose()
}

pub(crate) fn amount(content: &Content, key: RowKey) -> Result<Option<Money>, GuardError> {
    match content.row(key) {
        None => Ok(None),
        Some(RowValue::Amount(money)) => Ok(Some(money.clone())),
        Some(_) => Err(GuardError::ContentDiffers),
    }
}

/// Name and mark as the person has read them. On USSD the name in full comes beside the content.
pub(crate) fn name(
    content: &Content,
    confirmation: &Confirmation,
) -> Result<PayeeName, GuardError> {
    let check = word::<NameCheck>(content, RowKey::NameCheck)?.unwrap_or(NameCheck::Confirmed);
    let shown = word::<Name>(content, RowKey::ToName)?;
    let full = if confirmation.key.is_none() {
        confirmation.to_name.clone()
    } else {
        shown
    };
    match (check, full) {
        (NameCheck::Confirmed, Some(name)) => Ok(PayeeName::Confirmed(name)),
        (NameCheck::Differs, Some(name)) => Ok(PayeeName::Differs(name)),
        (NameCheck::NotChecked, name) => Ok(PayeeName::NotChecked(name)),
        _ => Err(GuardError::ContentDiffers),
    }
}

/// The payment, computed from the instruction. From the content come only the parts that no
/// instruction names: name, charges, exchange, day and for whom the person acts.
pub(crate) fn payment(
    (order, step): (&Order, Step),
    movement: MovementType,
    labels: &Labels,
    (content, confirmation): (&Content, &Confirmation),
) -> Result<Payment, GuardError> {
    let currency = order.amount.currency().clone();
    let nothing = Money::new(0, currency).map_err(|_| GuardError::ContentDiffers)?;
    let exchange = match (
        amount(content, RowKey::Received)?,
        word::<Rate>(content, RowKey::Rate)?,
    ) {
        (Some(received), Some(rate)) => Some(Exchange { received, rate }),
        (None, None) => None,
        _ => return Err(GuardError::ContentDiffers),
    };
    // Charges in another currency than the instruction are another content.
    let charges = amount(content, RowKey::Charges)?.unwrap_or(nothing);
    if charges.currency() != order.amount.currency() {
        return Err(GuardError::ContentDiffers);
    }
    Ok(Payment {
        movement,
        step,
        amount: order.amount.clone(),
        payee: payee(&order.to, labels)?,
        name: name(content, confirmation)?,
        charges,
        exchange,
        date: word::<Date>(content, RowKey::Date)?,
        from: word(content, RowKey::From)?,
    })
}

/// Refuses a payment that the person has confirmed for a later day.
pub(crate) fn is_due(payment: &Payment, desk: &Desk<'_>) -> Result<(), GuardError> {
    let today = day_of(desk.now, desk.home.day_begins()).ok_or(GuardError::GuardUnavailable)?;
    if payment.date.is_none_or(|date| date <= today) {
        Ok(())
    } else {
        Err(GuardError::ContentDiffers)
    }
}

/// Opens the payee statement. It must be of the connector that the money takes, and for this
/// destination. A mandate names no connector: there any registered one may have answered.
pub(crate) fn open_payee(
    desk: &mut Desk<'_>,
    text: Option<&String>,
    to_hash: Hash,
    connector: Option<&Text>,
) -> Result<Option<PayeeSeen>, GuardError> {
    let Some(text) = text else { return Ok(None) };
    let statement = desk
        .open_connector(text, true)
        .ok_or(GuardError::EvidenceInvalid)?;
    let body = statement.body();
    let same = connector.is_none_or(|connector| body.connector == *connector);
    match &body.seen {
        Seen::Payee(payee) if same && payee.to_hash == to_hash => Ok(Some(payee.clone())),
        _ => Err(GuardError::EvidenceInvalid),
    }
}

/// Compares the name and its mark with what the connector has answered. Without an answer the
/// person must have read that nobody has checked the name.
pub(crate) fn compare_name(name: &PayeeName, seen: Option<&PayeeSeen>) -> Result<(), GuardError> {
    let matched = seen.map_or(Match::NotChecked, |seen| seen.matched);
    let (shown, fits) = match name {
        PayeeName::Confirmed(shown) => (Some(shown), matched == Match::Exact),
        PayeeName::Differs(shown) => (Some(shown), matches!(matched, Match::Close | Match::None)),
        PayeeName::NotChecked(shown) => (shown.as_ref(), matched == Match::NotChecked),
    };
    let same = match (shown, seen) {
        (Some(shown), Some(seen)) => Hash::of(shown.as_str().as_bytes()) == seen.name_hash,
        _ => true,
    };
    if fits && same {
        Ok(())
    } else {
        Err(GuardError::ContentDiffers)
    }
}
