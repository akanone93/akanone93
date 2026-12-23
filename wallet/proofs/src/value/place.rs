// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Where money goes: the machine form of a destination, and what a person compares.

use alloc::borrow::ToOwned as _;
use alloc::format;
use alloc::string::String;

use crate::Refusal;
use crate::words::{
    AgentId, BillerId, GroupId, LoanId, MerchantId, PartnerId, SavingsId, TillId, Word,
};

/// A phone number in the form E.164, `+251911223344`: 7 to 15 digits, the first not zero. It
/// cannot be printed.
#[derive(Clone, PartialEq, Eq)]
pub struct Phone(String);

impl Word for Phone {
    fn guess(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('+')?;
        let fits = (7..=15).contains(&digits.len())
            && digits.bytes().all(|digit| digit.is_ascii_digit())
            && !digits.starts_with('0');
        fits.then(|| Self(text.to_owned()))
    }

    fn write(&self) -> String {
        self.0.clone()
    }
}

/// One part of a number or code that a person compares: 1 to 64 capitals and digits. A text with
/// small letters, spaces or hyphens is refused and never changed, because two numbers could then
/// look the same.
#[derive(Clone, PartialEq, Eq)]
pub struct Label(String);

impl Label {
    fn has_digits(&self, count: usize) -> bool {
        self.0.len() == count && self.0.bytes().all(|digit| digit.is_ascii_digit())
    }
}

impl Word for Label {
    fn guess(text: &str) -> Option<Self> {
        let fits = (1..=64).contains(&text.len())
            && text
                .bytes()
                .all(|letter| letter.is_ascii_uppercase() || letter.is_ascii_digit());
        fits.then(|| Self(text.to_owned()))
    }

    fn write(&self) -> String {
        self.0.clone()
    }
}

/// A card as a person knows it.
const HIDDEN: &str = "\u{2022}\u{2022}\u{2022}\u{2022} ";

/// A number or code that a person compares, as it stands in a confirmation: one or two parts of
/// capitals and digits, a provider with a phone number, or a card by its last four digits.
#[derive(Clone, PartialEq, Eq)]
pub struct Account(String);

impl Account {
    /// A card by its last four digits.
    ///
    /// # Errors
    /// [`Refusal::Content`] if these are not four digits.
    pub fn card(last_four: &Label) -> Result<Self, Refusal> {
        Self::read(&format!("{HIDDEN}{}", last_four.0))
    }

    /// Whether it names a card.
    pub(crate) fn is_card(&self) -> bool {
        self.0.starts_with(HIDDEN)
    }
}

impl Word for Account {
    fn guess(text: &str) -> Option<Self> {
        let fits = if let Some(digits) = text.strip_prefix(HIDDEN) {
            Label::guess(digits)?.has_digits(4)
        } else if let Some((first, second)) = text.split_once(' ') {
            Label::guess(first).is_some()
                && (Label::guess(second).is_some() || Phone::guess(second).is_some())
        } else {
            Label::guess(text).is_some()
        };
        fits.then(|| Self(text.to_owned()))
    }

    fn write(&self) -> String {
        self.0.clone()
    }
}

/// A loan, goal, deposit or group of this institution.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Held {
    /// A loan.
    Loan(LoanId),
    /// A goal or a deposit.
    Savings(SavingsId),
    /// A group.
    Group(GroupId),
}

impl Word for Held {
    fn guess(text: &str) -> Option<Self> {
        LoanId::guess(text)
            .map(Self::Loan)
            .or_else(|| SavingsId::guess(text).map(Self::Savings))
            .or_else(|| GroupId::guess(text).map(Self::Group))
    }

    fn write(&self) -> String {
        match self {
            Self::Loan(id) => id.write(),
            Self::Savings(id) => id.write(),
            Self::Group(id) => id.write(),
        }
    }
}

/// Reference of a payment without its hyphens: ten characters of Crockford Base32 and a check
/// character, which is not computed again here.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PaymentReference(String);

impl Word for PaymentReference {
    fn guess(text: &str) -> Option<Self> {
        let known = |letter| b"0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(&letter);
        (text.len() == 11 && text.bytes().all(known)).then(|| Self(text.to_owned()))
    }

    fn write(&self) -> String {
        self.0.clone()
    }
}

/// A destination in its machine form. An endpoint without such a form is refused. It cannot be
/// printed.
#[derive(Clone, PartialEq, Eq)]
pub enum Destination {
    /// `phone:+251911223344`.
    Phone(Phone),
    /// `number:471930582684`, a wallet of this institution.
    Number(Label),
    /// `held:<ID>`.
    Held(Held),
    /// `origin:K7QM4T2X9PC`, the origin of the payment that is given back.
    Origin(PaymentReference),
    /// `bank:<code of the bank>:<number>`.
    Bank(Label, Label),
    /// `wallet:<provider>:<phone number>`.
    Wallet(Label, Phone),
    /// `biller:bil_…:<number of the customer>`.
    Biller(BillerId, Label),
    /// `merchant:mer_…:til_…`.
    Merchant(MerchantId, TillId),
    /// `agent:agt_…`.
    Agent(AgentId),
    /// `card:<reference>`.
    Card(Label),
    /// `partner:ptn_…:<reference>`.
    Partner(PartnerId, Label),
}

/// Reads two words with a colon between them.
fn pair<A: Word, B: Word>(text: &str) -> Option<(A, B)> {
    let (first, second) = text.split_once(':')?;
    Some((A::guess(first)?, B::guess(second)?))
}

impl Word for Destination {
    fn guess(text: &str) -> Option<Self> {
        let (word, rest) = text.split_once(':')?;
        match word {
            "phone" => Phone::guess(rest).map(Self::Phone),
            "number" => Label::guess(rest)
                .filter(|number| number.has_digits(rest.len()))
                .map(Self::Number),
            "held" => Held::guess(rest).map(Self::Held),
            "origin" => PaymentReference::guess(rest).map(Self::Origin),
            "bank" => pair(rest).map(|(bank, number)| Self::Bank(bank, number)),
            "wallet" => pair(rest).map(|(provider, phone)| Self::Wallet(provider, phone)),
            "biller" => pair(rest).map(|(biller, number)| Self::Biller(biller, number)),
            "merchant" => pair(rest).map(|(merchant, till)| Self::Merchant(merchant, till)),
            "agent" => AgentId::guess(rest).map(Self::Agent),
            "card" => Label::guess(rest).map(Self::Card),
            "partner" => pair(rest).map(|(partner, number)| Self::Partner(partner, number)),
            _ => None,
        }
    }

    fn write(&self) -> String {
        match self {
            Self::Phone(phone) => format!("phone:{}", phone.0),
            Self::Number(number) => format!("number:{}", number.0),
            Self::Held(held) => format!("held:{}", held.write()),
            Self::Origin(reference) => format!("origin:{}", reference.0),
            Self::Bank(bank, number) => format!("bank:{}:{}", bank.0, number.0),
            Self::Wallet(provider, phone) => format!("wallet:{}:{}", provider.0, phone.0),
            Self::Biller(biller, number) => format!("biller:{}:{}", biller.write(), number.0),
            Self::Merchant(merchant, till) => {
                format!("merchant:{}:{}", merchant.write(), till.write())
            }
            Self::Agent(agent) => format!("agent:{}", agent.write()),
            Self::Card(reference) => format!("card:{}", reference.0),
            Self::Partner(partner, number) => format!("partner:{}:{}", partner.write(), number.0),
        }
    }
}

/// A destination with what a person knows it by.
#[derive(Clone, PartialEq, Eq)]
pub struct Payee {
    to: Destination,
    label: Option<Label>,
}

/// What stands in the row `to_account`.
pub(crate) enum ToAccount {
    Phone(Phone),
    Account(Account),
}

impl Payee {
    /// `label` comes from the checking part's own register: the short code of a biller or
    /// partner, the number of a till or outlet, the last four digits of a card. It is refused for
    /// every other destination, whose machine form says everything, and refused if it is missing.
    ///
    /// # Errors
    /// [`Refusal::Content`].
    pub fn new(to: Destination, label: Option<Label>) -> Result<Self, Refusal> {
        let payee = Self { to, label };
        payee.shown().map(|_| payee)
    }

    /// The destination.
    #[must_use]
    pub const fn to(&self) -> &Destination {
        &self.to
    }

    /// Whether the name beside it is that of a shop, biller, outlet, partner, own goal or group,
    /// and not of a person.
    pub(crate) const fn is_place(&self) -> bool {
        match self.to {
            Destination::Held(_)
            | Destination::Biller(..)
            | Destination::Merchant(..)
            | Destination::Agent(_)
            | Destination::Partner(..) => true,
            Destination::Phone(_)
            | Destination::Number(_)
            | Destination::Origin(_)
            | Destination::Bank(..)
            | Destination::Wallet(..)
            | Destination::Card(_) => false,
        }
    }

    pub(crate) fn shown(&self) -> Result<ToAccount, Refusal> {
        let account = match (&self.to, &self.label) {
            (Destination::Phone(phone), None) => return Ok(ToAccount::Phone(phone.clone())),
            (Destination::Number(number), None)
            | (Destination::Merchant(..) | Destination::Agent(_), Some(number)) => number.0.clone(),
            (Destination::Held(held), None) => last_six(&held.write())?,
            (Destination::Origin(reference), None) => reference.0.clone(),
            (Destination::Bank(first, second), None)
            | (Destination::Biller(_, second) | Destination::Partner(_, second), Some(first)) => {
                format!("{} {}", first.0, second.0)
            }
            (Destination::Wallet(provider, phone), None) => format!("{} {}", provider.0, phone.0),
            (Destination::Card(_), Some(last_four)) => {
                return Account::card(last_four).map(ToAccount::Account);
            }
            _ => return Err(Refusal::Content),
        };
        Account::read(&account).map(ToAccount::Account)
    }
}

/// The last six characters of an ID in capitals.
fn last_six(id: &str) -> Result<String, Refusal> {
    let start = id.len().checked_sub(6).ok_or(Refusal::Content)?;
    let end = id.get(start..).ok_or(Refusal::Content)?;
    Ok(end.to_ascii_uppercase())
}
