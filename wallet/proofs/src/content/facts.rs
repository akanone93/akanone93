// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The facts of every act that is not one payment.

use alloc::vec;
use alloc::vec::Vec;

use super::acts::{ActCode, Rows};
use super::declared::{Document, Subject};
use super::payment::row;
use super::row::{Row, RowKey, RowValue};
use crate::value::calendar::{Date, Schedule};
use crate::value::codes::{CodePurpose, Country};
use crate::value::money::Money;
use crate::value::place::{Account, Destination, Payee};
use crate::value::text::{Line, Name};
use crate::words::{Hash, PartyId};
use crate::{Channel, Refusal};

/// What somebody confirms for another person: an agent who hands over cash for a customer, and
/// every content that a second person signs (guardian, trusted person, second user of a company).
/// The content names this person in the member `for`, so that the confirmation cannot serve
/// another one.
#[derive(Clone, PartialEq, Eq)]
pub struct ConfirmedFor<A> {
    /// The facts of the act.
    pub facts: A,
    /// The person or company for whom it is confirmed.
    pub party: PartyId,
}

impl<A: Rows> Rows for ConfirmedFor<A> {
    fn code(&self) -> Result<ActCode, Refusal> {
        self.facts.code()
    }

    fn rows(&self, channel: Channel) -> Result<Vec<Row>, Refusal> {
        self.facts.rows(channel)
    }

    fn hash(&self) -> Option<Hash> {
        self.facts.hash()
    }

    fn signer(&self) -> Option<Hash> {
        self.facts.signer()
    }

    fn for_party(&self) -> Option<&PartyId> {
        Some(&self.party)
    }
}

/// `payment_file`: a container of payments.
#[derive(Clone, PartialEq, Eq)]
pub struct PaymentFile {
    /// The number of payments, above zero.
    pub count: u64,
    /// The sum of the payments, above zero.
    pub total: Money,
    /// The name of the file.
    pub file: Line,
    /// The root of the items.
    pub root: Hash,
}

impl Rows for PaymentFile {
    fn code(&self) -> Result<ActCode, Refusal> {
        Ok(ActCode::PaymentFile)
    }

    fn rows(&self, _: Channel) -> Result<Vec<Row>, Refusal> {
        Ok(vec![
            row(RowKey::Count, count(self.count)?),
            row(RowKey::Total, RowValue::Amount(self.total.above_zero()?)),
            row(RowKey::File, RowValue::Text(self.file.clone())),
        ])
    }

    fn hash(&self) -> Option<Hash> {
        Some(self.root)
    }
}

/// `mandate`: the consent for repeated payments.
#[derive(Clone, PartialEq, Eq)]
pub struct Mandate {
    /// Where the money goes.
    pub payee: Payee,
    /// Whose name stands there.
    pub name: Name,
    /// The largest amount of one execution, above zero.
    pub most: Money,
    /// Rhythm, number of executions and last day.
    pub schedule: Schedule,
}

impl Rows for Mandate {
    fn code(&self) -> Result<ActCode, Refusal> {
        Ok(ActCode::Mandate)
    }

    fn rows(&self, _: Channel) -> Result<Vec<Row>, Refusal> {
        Ok(vec![
            row(RowKey::ToAccount, self.payee.shown()?.into()),
            row(RowKey::ToName, RowValue::Name(self.name.clone())),
            row(RowKey::Most, RowValue::Amount(self.most.above_zero()?)),
            row(RowKey::Schedule, RowValue::Schedule(self.schedule)),
        ])
    }
}

/// `loan_accept`: the contract of a loan.
#[derive(Clone, PartialEq, Eq)]
pub struct LoanAccept {
    /// What is paid out, above zero.
    pub amount: Money,
    /// What is to be paid back, in the same currency and not less.
    pub total: Money,
    /// The day until which it is to be paid back.
    pub last_day: Date,
    /// The contract.
    pub contract: Hash,
}

impl Rows for LoanAccept {
    fn code(&self) -> Result<ActCode, Refusal> {
        Ok(ActCode::LoanAccept)
    }

    fn rows(&self, _: Channel) -> Result<Vec<Row>, Refusal> {
        if self.total.currency() != self.amount.currency()
            || self.total.minor_units() < self.amount.minor_units()
        {
            return Err(Refusal::Content);
        }
        Ok(vec![
            row(RowKey::Amount, RowValue::Amount(self.amount.above_zero()?)),
            row(RowKey::Total, RowValue::Amount(self.total.clone())),
            row(RowKey::LastDay, RowValue::Date(self.last_day)),
        ])
    }

    fn hash(&self) -> Option<Hash> {
        Some(self.contract)
    }
}

/// `document`: another contract or terms.
#[derive(Clone, PartialEq, Eq)]
pub struct Accept {
    /// Which one.
    pub document: Document,
    /// The number of its pages, above zero.
    pub pages: u64,
    /// The document itself.
    pub content: Hash,
}

impl Rows for Accept {
    fn code(&self) -> Result<ActCode, Refusal> {
        Ok(ActCode::Document)
    }

    fn rows(&self, _: Channel) -> Result<Vec<Row>, Refusal> {
        Ok(vec![
            row(RowKey::Document, RowValue::code(&self.document)?),
            row(RowKey::Pages, count(self.pages)?),
        ])
    }

    fn hash(&self) -> Option<Hash> {
        Some(self.content)
    }
}

/// `payer_code`: the making of a payer code.
#[derive(Clone, PartialEq, Eq)]
pub struct PayerCode {
    /// What it is good for.
    pub purpose: CodePurpose,
    /// The largest total: above zero for cash and payments, zero for the other purposes.
    pub most: Money,
    /// The one outlet or till that may use it, where there is one.
    pub only: Option<Payee>,
}

impl Rows for PayerCode {
    fn code(&self) -> Result<ActCode, Refusal> {
        Ok(ActCode::PayerCode)
    }

    fn rows(&self, _: Channel) -> Result<Vec<Row>, Refusal> {
        let pays = matches!(
            self.purpose,
            CodePurpose::CashOut | CodePurpose::MerchantPayment
        );
        if pays != (self.most.minor_units() > 0) {
            return Err(Refusal::Content);
        }
        let mut rows = vec![
            row(RowKey::Purpose, RowValue::code(&self.purpose)?),
            row(RowKey::Most, RowValue::Amount(self.most.clone())),
        ];
        if let Some(only) = &self.only {
            if !matches!(only.to(), Destination::Agent(_) | Destination::Merchant(..)) {
                return Err(Refusal::Content);
            }
            rows.push(row(RowKey::ToAccount, only.shown()?.into()));
        }
        Ok(rows)
    }
}

/// `card_online`: an online card payment.
#[derive(Clone, PartialEq, Eq)]
pub struct CardOnline {
    /// The card by its last four digits.
    pub card: Account,
    /// The amount as the shop asks it, above zero.
    pub amount: Money,
    /// The shop as the processor sent it.
    pub shop: Name,
    /// The country of the shop.
    pub country: Country,
    /// The total in the currency of the card, only where it is another one.
    pub total: Option<Money>,
}

impl Rows for CardOnline {
    fn code(&self) -> Result<ActCode, Refusal> {
        Ok(ActCode::CardOnline)
    }

    fn rows(&self, _: Channel) -> Result<Vec<Row>, Refusal> {
        let mut rows = vec![
            row(RowKey::Card, RowValue::Account(self.card.clone())),
            row(RowKey::Amount, RowValue::Amount(self.amount.above_zero()?)),
            row(RowKey::ToName, RowValue::Name(self.shop.clone())),
            row(RowKey::Country, RowValue::code(&self.country)?),
        ];
        if let Some(total) = &self.total {
            if total.currency() == self.amount.currency() {
                return Err(Refusal::Content);
            }
            rows.push(row(RowKey::Total, RowValue::Amount(total.above_zero()?)));
        }
        Ok(rows)
    }
}

/// `payout_now`: the payout at once of an open batch.
#[derive(Clone, PartialEq, Eq)]
pub struct PayoutNow {
    /// The amount, above zero.
    pub amount: Money,
    /// What the payout costs, in the same currency; may be zero.
    pub charges: Money,
    /// The account of the merchant or agent to which it goes. A phone number is refused, and so is
    /// the origin of a payment.
    pub payee: Payee,
    /// The day on which the money is expected to arrive.
    pub day: Date,
}

impl Rows for PayoutNow {
    fn code(&self) -> Result<ActCode, Refusal> {
        Ok(ActCode::PayoutNow)
    }

    fn rows(&self, _: Channel) -> Result<Vec<Row>, Refusal> {
        if self.charges.currency() != self.amount.currency()
            || matches!(self.payee.to(), Destination::Origin(_))
        {
            return Err(Refusal::Content);
        }
        Ok(vec![
            row(RowKey::Amount, RowValue::Amount(self.amount.above_zero()?)),
            row(RowKey::Charges, RowValue::Amount(self.charges.clone())),
            row(RowKey::ToAccount, self.payee.shown()?.into()),
            row(RowKey::Day, RowValue::Date(self.day)),
        ])
    }
}

/// `change`: every other operation that needs an approval.
#[derive(Clone, PartialEq, Eq)]
pub struct Change {
    /// What is changed.
    pub subject: Subject,
    /// The value before, where it helps, of the type that the subject declares.
    pub old_value: Option<RowValue>,
    /// The value after, of the type that the subject declares.
    pub new_value: RowValue,
}

impl Rows for Change {
    fn code(&self) -> Result<ActCode, Refusal> {
        Ok(ActCode::Change)
    }

    fn rows(&self, channel: Channel) -> Result<Vec<Row>, Refusal> {
        if !self.subject.takes(self.old_value.as_ref(), &self.new_value) {
            return Err(Refusal::Content);
        }
        let shown = |value: &RowValue| match value {
            RowValue::Name(name) if channel == Channel::Ussd => RowValue::Name(name.masked()),
            other => other.clone(),
        };
        let mut rows = vec![row(RowKey::Subject, RowValue::code(&self.subject)?)];
        if let Some(old) = &self.old_value {
            rows.push(row(RowKey::OldValue, shown(old)));
        }
        rows.push(row(RowKey::NewValue, shown(&self.new_value)));
        Ok(rows)
    }
}

/// `phone_add`: the enrolment of a phone. Only the phone key that it names can sign it.
#[derive(Clone, PartialEq, Eq)]
pub struct PhoneAdd {
    /// The model.
    pub model: Line,
    /// Thumbprint of the phone key.
    pub phone_key: Hash,
    /// Thumbprint of the approval key, where the phone has one; another key than the phone key.
    pub approval_key: Option<Hash>,
    /// The first envelope of the new PIN: needed at a registration, refused for a further phone.
    pub first_envelope: Option<Hash>,
}

impl Rows for PhoneAdd {
    fn code(&self) -> Result<ActCode, Refusal> {
        Ok(ActCode::PhoneAdd)
    }

    fn rows(&self, _: Channel) -> Result<Vec<Row>, Refusal> {
        let mut rows = vec![
            row(RowKey::Phone, RowValue::Text(self.model.clone())),
            row(RowKey::PhoneKey, RowValue::text(&self.phone_key)?),
        ];
        if let Some(key) = &self.approval_key {
            if *key == self.phone_key {
                return Err(Refusal::Content);
            }
            rows.push(row(RowKey::ApprovalKey, RowValue::text(key)?));
        }
        Ok(rows)
    }

    fn hash(&self) -> Option<Hash> {
        self.first_envelope
    }

    fn signer(&self) -> Option<Hash> {
        Some(self.phone_key)
    }
}

/// The acts without rows: a session or a new PIN.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Entry {
    /// `sign_in`.
    SignIn,
    /// `view`: private pages on USSD.
    View,
    /// `pin_new`: the first entry of a new PIN.
    PinNew,
    /// `pin_again`: the second entry, with the hash of the first envelope.
    PinAgain(Hash),
    /// `pin_present`: the present PIN, with the hash of the first envelope.
    PinPresent(Hash),
}

impl Rows for Entry {
    fn code(&self) -> Result<ActCode, Refusal> {
        Ok(match self {
            Self::SignIn => ActCode::SignIn,
            Self::View => ActCode::View,
            Self::PinNew => ActCode::PinNew,
            Self::PinAgain(_) => ActCode::PinAgain,
            Self::PinPresent(_) => ActCode::PinPresent,
        })
    }

    fn rows(&self, _: Channel) -> Result<Vec<Row>, Refusal> {
        Ok(Vec::new())
    }

    fn hash(&self) -> Option<Hash> {
        match self {
            Self::SignIn | Self::View | Self::PinNew => None,
            Self::PinAgain(envelope) | Self::PinPresent(envelope) => Some(*envelope),
        }
    }
}

fn count(number: u64) -> Result<RowValue, Refusal> {
    if number == 0 {
        Err(Refusal::Content)
    } else {
        Ok(RowValue::Number(number))
    }
}
