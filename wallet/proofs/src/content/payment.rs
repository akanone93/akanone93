// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The facts of one payment.

use alloc::vec::Vec;

use super::acts::{ActCode, Rows};
use super::movement::{MovementType, Step};
use super::row::{Row, RowKey, RowValue};
use crate::value::calendar::Date;
use crate::value::codes::NameCheck;
use crate::value::money::{Money, Rate};
use crate::value::place::{Destination, Payee};
use crate::value::text::{Line, Name};
use crate::{Channel, Refusal};

/// The name that the receiving side gave, and how it fits what the person typed.
#[derive(Clone, PartialEq, Eq)]
pub enum PayeeName {
    /// It is the name that the person typed.
    Confirmed(Name),
    /// It is another name.
    Differs(Name),
    /// Nobody has compared it, or the receiving side gave none.
    NotChecked(Option<Name>),
}

impl PayeeName {
    const fn parts(&self) -> (Option<&Name>, NameCheck) {
        match self {
            Self::Confirmed(name) => (Some(name), NameCheck::Confirmed),
            Self::Differs(name) => (Some(name), NameCheck::Differs),
            Self::NotChecked(name) => (name.as_ref(), NameCheck::NotChecked),
        }
    }
}

/// What arrives after an exchange, and at which rate.
#[derive(Clone, PartialEq, Eq)]
pub struct Exchange {
    /// What arrives.
    pub received: Money,
    /// The rate between the two currencies.
    pub rate: Rate,
}

/// The facts of one payment. The act follows from the type of the movement, and the total is
/// computed, so neither can be wrong.
#[derive(Clone, PartialEq, Eq)]
pub struct Payment {
    /// The type of the movement.
    pub movement: MovementType,
    /// Which confirmation of the movement it is.
    pub step: Step,
    /// The amount, above zero.
    pub amount: Money,
    /// Where it goes. A `refund` goes to an origin, and nothing else does.
    pub payee: Payee,
    /// Whose name stands there.
    pub name: PayeeName,
    /// What the payer pays besides the amount, in the same currency; may be zero.
    pub charges: Money,
    /// With an exchange only, and always for `fx_conversion`.
    pub exchange: Option<Exchange>,
    /// The day, where it is not today.
    pub date: Option<Date>,
    /// The company, outlet or child for which the person acts.
    pub from: Option<Line>,
}

impl Payment {
    fn exchange_rows(&self, rows: &mut Vec<Row>) -> Result<(), Refusal> {
        let Some(Exchange { received, rate }) = &self.exchange else {
            return if self.movement == MovementType::FxConversion {
                Err(Refusal::Content)
            } else {
                Ok(())
            };
        };
        if !rate.joins(self.amount.currency(), received.currency()) {
            return Err(Refusal::Content);
        }
        rows.push(row(
            RowKey::Received,
            RowValue::Amount(received.above_zero()?),
        ));
        rows.push(row(RowKey::Rate, RowValue::text(rate)?));
        Ok(())
    }
}

impl Rows for Payment {
    fn code(&self) -> Result<ActCode, Refusal> {
        let origin = matches!(self.payee.to(), Destination::Origin(_));
        self.movement
            .act(self.step)
            .filter(|act| act.is_payment() && origin == (*act == ActCode::PaymentRefund))
            .ok_or(Refusal::Content)
    }

    fn rows(&self, channel: Channel) -> Result<Vec<Row>, Refusal> {
        let short = channel == Channel::Ussd;
        let mut rows = Vec::new();
        rows.push(row(
            RowKey::Amount,
            RowValue::Amount(self.amount.above_zero()?),
        ));
        rows.push(row(RowKey::ToAccount, self.payee.shown()?.into()));
        let (name, check) = self.name.parts();
        if let Some(name) = name {
            let name = match (short, self.payee.is_place()) {
                (false, _) => name.clone(),
                (true, true) => name.shortened(),
                (true, false) => name.masked(),
            };
            rows.push(row(RowKey::ToName, RowValue::Name(name)));
        }
        if !short || check != NameCheck::Confirmed {
            rows.push(row(RowKey::NameCheck, RowValue::code(&check)?));
        }
        let total = self.amount.plus(&self.charges)?;
        if !short || self.charges.minor_units() > 0 {
            rows.push(row(RowKey::Charges, RowValue::Amount(self.charges.clone())));
            rows.push(row(RowKey::Total, RowValue::Amount(total)));
        }
        self.exchange_rows(&mut rows)?;
        if let Some(date) = self.date {
            rows.push(row(RowKey::Date, RowValue::Date(date)));
        }
        if let Some(from) = &self.from {
            rows.push(row(RowKey::From, RowValue::Text(from.clone())));
        }
        Ok(rows)
    }
}

pub(super) const fn row(key: RowKey, value: RowValue) -> Row {
    Row { key, value }
}
