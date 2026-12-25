// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The rows of a content: key, type and value.

use super::declared;
use crate::value::calendar::{Date, Schedule};
use crate::value::codes::{CodePurpose, Country, NameCheck};
use crate::value::money::{Money, Percent, Rate};
use crate::value::place::{Account, Phone, ToAccount};
use crate::value::text::{Line, Name};
use crate::words::{Hash, Word};
use crate::{Instant, Object, Refusal};
use alloc::borrow::ToOwned as _;
use alloc::string::String;

codes! {
    /// The type of a value, by which the runtime of the platform formats it.
    pub enum RowType {
        /// [`Money`].
        Amount = "amount",
        /// [`Account`].
        Account = "account",
        /// [`Phone`].
        Phone = "phone",
        /// [`Date`].
        Date = "date",
        /// [`Instant`].
        Instant = "instant",
        /// [`Schedule`].
        Schedule = "schedule",
        /// [`Percent`].
        Percent = "percent",
        /// A count.
        Number = "number",
        /// [`Code`].
        Code = "code",
        /// [`Name`].
        Name = "name",
        /// [`Line`].
        Text = "text",
    }
}

codes! {
    /// The key of a row, for which the translation holds the label.
    pub enum RowKey {
        /// The amount.
        Amount = "amount",
        /// The destination.
        ToAccount = "to_account",
        /// The name that the receiving side gave.
        ToName = "to_name",
        /// How this name fits.
        NameCheck = "name_check",
        /// What the payer pays besides the amount.
        Charges = "charges",
        /// Amount and charges, or the sum of a container or loan.
        Total = "total",
        /// What arrives after an exchange.
        Received = "received",
        /// The exchange rate.
        Rate = "rate",
        /// The day, where it is not today.
        Date = "date",
        /// For whom the person acts.
        From = "from",
        /// The number of payments.
        Count = "count",
        /// The name of the file.
        File = "file",
        /// The largest amount.
        Most = "most",
        /// The rhythm.
        Schedule = "schedule",
        /// The last day.
        LastDay = "last_day",
        /// The contract or terms.
        Document = "document",
        /// The number of pages.
        Pages = "pages",
        /// What a payer code is good for.
        Purpose = "purpose",
        /// The card.
        Card = "card",
        /// The country of a shop.
        Country = "country",
        /// The day on which money is expected to arrive.
        Day = "day",
        /// What is changed.
        Subject = "subject",
        /// The value before.
        OldValue = "old_value",
        /// The value after.
        NewValue = "new_value",
        /// The model of a phone.
        Phone = "phone",
        /// Thumbprint of the phone key.
        PhoneKey = "phone_key",
        /// Thumbprint of the approval key.
        ApprovalKey = "approval_key",
    }
}

/// A code as a value: 1 to 40 small letters, digits and underscores. Whether it stands in the
/// closed list of its key is checked with the row.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Code(String);

impl Word for Code {
    fn guess(text: &str) -> Option<Self> {
        let fits = (1..=40).contains(&text.len())
            && text.bytes().all(|letter| {
                letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == b'_'
            });
        fits.then(|| Self(text.to_owned()))
    }

    fn write(&self) -> String {
        self.0.clone()
    }
}

/// A value with its type. It can hold something of a person, so it cannot be printed.
#[derive(Clone, PartialEq, Eq)]
pub enum RowValue {
    /// Money.
    Amount(Money),
    /// A number or code that a person compares.
    Account(Account),
    /// A phone number.
    Phone(Phone),
    /// A day.
    Date(Date),
    /// A moment.
    Instant(Instant),
    /// A rhythm.
    Schedule(Schedule),
    /// A percentage.
    Percent(Percent),
    /// A count.
    Number(u64),
    /// A code.
    Code(Code),
    /// A name.
    Name(Name),
    /// Another text.
    Text(Line),
}

impl RowValue {
    /// The type of the value.
    #[must_use]
    pub const fn kind(&self) -> RowType {
        match self {
            Self::Amount(_) => RowType::Amount,
            Self::Account(_) => RowType::Account,
            Self::Phone(_) => RowType::Phone,
            Self::Date(_) => RowType::Date,
            Self::Instant(_) => RowType::Instant,
            Self::Schedule(_) => RowType::Schedule,
            Self::Percent(_) => RowType::Percent,
            Self::Number(_) => RowType::Number,
            Self::Code(_) => RowType::Code,
            Self::Name(_) => RowType::Name,
            Self::Text(_) => RowType::Text,
        }
    }

    /// The one text form.
    #[must_use]
    pub fn write(&self) -> String {
        match self {
            Self::Amount(value) => value.write(),
            Self::Account(value) => value.write(),
            Self::Phone(value) => value.write(),
            Self::Date(value) => value.write(),
            Self::Instant(value) => value.write(),
            Self::Schedule(value) => value.write(),
            Self::Percent(value) => value.write(),
            Self::Number(value) => value.write(),
            Self::Code(value) => value.write(),
            Self::Name(value) => value.write(),
            Self::Text(value) => value.write(),
        }
    }

    /// Reads the one text form of the type and refuses every other text.
    ///
    /// # Errors
    /// [`Refusal::Content`].
    pub fn read(kind: RowType, text: &str) -> Result<Self, Refusal> {
        match kind {
            RowType::Amount => Word::read(text).map(Self::Amount),
            RowType::Account => Word::read(text).map(Self::Account),
            RowType::Phone => Word::read(text).map(Self::Phone),
            RowType::Date => Word::read(text).map(Self::Date),
            RowType::Instant => Word::read(text).map(Self::Instant),
            RowType::Schedule => Word::read(text).map(Self::Schedule),
            RowType::Percent => Word::read(text).map(Self::Percent),
            RowType::Number => Word::read(text).map(Self::Number),
            RowType::Code => Word::read(text).map(Self::Code),
            RowType::Name => Word::read(text).map(Self::Name),
            RowType::Text => Word::read(text).map(Self::Text),
        }
    }

    /// The code of an enumeration.
    pub(crate) fn code(word: &impl Word) -> Result<Self, Refusal> {
        Code::read(&word.write()).map(Self::Code)
    }

    /// Something else with a form of its own, for which the contract has the type `text`.
    pub(crate) fn text(word: &impl Word) -> Result<Self, Refusal> {
        Line::read(&word.write()).map(Self::Text)
    }
}

impl From<ToAccount> for RowValue {
    fn from(shown: ToAccount) -> Self {
        match shown {
            ToAccount::Phone(phone) => Self::Phone(phone),
            ToAccount::Account(account) => Self::Account(account),
        }
    }
}

members! {
    /// A row as it is written.
    struct Written {
        "key" key: RowKey,
        "type" kind: RowType,
        "value" value: Filled,
    }
}

/// Any text that is not empty; its type is checked afterwards.
#[derive(Clone, PartialEq, Eq)]
struct Filled(String);

impl Word for Filled {
    fn guess(text: &str) -> Option<Self> {
        Some(Self(text.to_owned()))
    }

    fn write(&self) -> String {
        self.0.clone()
    }
}

/// One row: what the runtime shows on a line of its own.
#[derive(Clone, PartialEq, Eq)]
pub struct Row {
    pub(crate) key: RowKey,
    pub(crate) value: RowValue,
}

impl Row {
    /// The key.
    #[must_use]
    pub const fn key(&self) -> RowKey {
        self.key
    }

    /// The value.
    #[must_use]
    pub const fn value(&self) -> &RowValue {
        &self.value
    }

    pub(crate) fn put(&self) -> Result<Object, Refusal> {
        use crate::members::{INSIDE, Members as _};
        let mut row = Object::new();
        Written {
            key: self.key,
            kind: self.value.kind(),
            value: Filled(self.value.write()),
        }
        .put(&mut row, INSIDE)?;
        Ok(row)
    }

    pub(crate) fn take(mut row: Object) -> Result<Self, Refusal> {
        use crate::members::{INSIDE, Members as _};
        let written = Written::take(&mut row, INSIDE)?;
        row.finish()?;
        Ok(Self {
            key: written.key,
            value: RowValue::read(written.kind, &written.value.0)?,
        })
    }

    /// Whether the value stands in the closed list of its key, or has the form that the key asks
    /// for beyond its type.
    pub(crate) fn is_listed(&self) -> bool {
        let text = self.value.write();
        match self.key {
            RowKey::NameCheck => NameCheck::read(&text).is_ok(),
            RowKey::Purpose => CodePurpose::read(&text).is_ok(),
            RowKey::Country => Country::read(&text).is_ok(),
            RowKey::Document => declared::Document::read(&text).is_ok(),
            RowKey::Subject => declared::Subject::read(&text).is_ok(),
            RowKey::Rate => Rate::read(&text).is_ok(),
            RowKey::PhoneKey | RowKey::ApprovalKey => Hash::read(&text).is_ok(),
            RowKey::Card => matches!(&self.value, RowValue::Account(card) if card.is_card()),
            _ => true,
        }
    }
}
