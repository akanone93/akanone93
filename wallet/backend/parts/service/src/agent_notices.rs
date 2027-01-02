// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What each notice of `agents` is in `messages`: the key of its text, what makes it one of a
//! kind, and its values (messages §15).

use agents::Notice;
use kit_ids::Instant;
use kit_money::{Currency, Money};
use standing::House;

use crate::net::Filled;

/// The key of the text, what makes the notice one of a kind, and the values.
pub(crate) type Message = (&'static str, String, Filled);

fn reference(reference: &str) -> Filled {
    Filled::default().text("reference", reference)
}

/// The message of a notice; nothing for a currency that nobody knows.
pub(crate) fn message(house: &House, notice: &Notice) -> Option<Message> {
    use Notice as N;
    let on = |at: &Instant| {
        (
            at.to_string(),
            Filled::default().date("date", house.now(*at).0),
        )
    };
    let (template, (once, values)) = match notice {
        N::CashDeposited { .. }
        | N::CashWithdrawn { .. }
        | N::CashOutPaid { .. }
        | N::PaidAtOutlet { .. } => {
            return cash(house.currency, notice);
        }
        N::RebalanceEnded { request } => ("rebalance_ended", alone(request)),
        N::RebalanceAsked { request } => ("rebalance_question", alone(request)),
        N::CashDifference { shift } => ("shift_difference", alone(shift)),
        N::ShiftNotCounted { shift } => ("shift_not_counted", alone(shift)),
        N::HandoverAsked { reference } => ("handover_question", named(reference)),
        N::HandoverDisputed { reference } => ("handover_disputed", named(reference)),
        N::HandoverDecided { reference } => ("handover_decided", named(reference)),
        N::TrainingDue { due } => ("training_due", on(due)),
        N::ClassNarrows { from } => ("class_narrows", on(from)),
        N::ServiceDone {
            outlet_number,
            reference,
        } => ("agent_service_done", at_outlet(reference, outlet_number)),
        N::ServiceFailed {
            outlet_number,
            reference,
        } => ("agent_service_failed", at_outlet(reference, outlet_number)),
        N::CardHandedOut {
            outlet_number,
            reference,
        } => ("agent_card_done", at_outlet(reference, outlet_number)),
    };
    Some((template, once, values))
}

fn alone(id: &str) -> (String, Filled) {
    (id.to_owned(), Filled::default())
}

fn named(id: &str) -> (String, Filled) {
    (id.to_owned(), reference(id))
}

fn at_outlet(id: &str, outlet: &str) -> (String, Filled) {
    (id.to_owned(), reference(id).text("outlet", outlet))
}

/// The notices with an amount.
fn cash(own: Currency, notice: &Notice) -> Option<Message> {
    let money = |code: &str, minor: i64| Some(Money::new(Currency::parse(code).ok()?, minor));
    Some(match notice {
        Notice::CashDeposited {
            amount_minor,
            fee_minor,
            currency,
            outlet_number,
            outlet_name,
            reference,
        } => {
            let (once, values) = at_outlet(reference, outlet_number);
            let values = values
                .text("outlet_name", outlet_name)
                .money("money", money(currency, *amount_minor)?)
                .money("fee", money(currency, *fee_minor)?);
            ("cash_in_done", once, values)
        }
        Notice::CashWithdrawn {
            amount_minor,
            currency,
            outlet_number,
            outlet_name,
            reference,
        } => {
            let (once, values) = at_outlet(reference, outlet_number);
            let values = values
                .text("outlet_name", outlet_name)
                .money("money", money(currency, *amount_minor)?);
            ("cash_out_done", once, values)
        }
        Notice::PaidAtOutlet {
            amount_minor,
            currency,
            outlet_number,
            outlet_name,
            reference,
        } => {
            let (once, values) = at_outlet(reference, outlet_number);
            let values = values
                .text("outlet_name", outlet_name)
                .money("money", money(currency, *amount_minor)?);
            ("outlet_receipt", once, values)
        }
        Notice::CashOutPaid {
            amount_minor,
            reference,
        } => {
            let (once, values) = named(reference);
            let paid = Money::new(own, *amount_minor);
            ("cash_out_paid", once, values.money("money", paid))
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    // Verifies: AGT-055, AGT-105.
    #[test]
    fn an_amount_in_no_known_currency_is_never_told() {
        let told = |code: &str| {
            let currency = code.to_owned();
            let (text, own) = (String::new, Currency::parse("XOF").unwrap());
            cash(
                own,
                &Notice::CashWithdrawn {
                    amount_minor: 5,
                    currency,
                    outlet_number: text(),
                    outlet_name: text(),
                    reference: "r-1".to_owned(),
                },
            )
        };
        let (template, once, _) = told("XOF").unwrap();
        assert_eq!((template, &*once), ("cash_out_done", "r-1"));
        assert!(told("").is_none());
        assert!(told("birr").is_none());
    }
}
