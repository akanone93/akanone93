// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What statements, letters, sharing and top-ups need from others. The composing program
//! answers it from `ledger`, `core_banking`, `movement`, `parties`, the store of files and the
//! part that may sign documents (ACC-052). Without it these operations answer `FeatureDisabled`.

use core::time::Duration;

use kit_class::Personal;
use kit_contract::Language;
use kit_ids::{Instant, MovementId, PartyId, QuoteId};
use kit_money::Money;
use serde_json::Value;

use crate::sources::{Asking, Target};
use crate::{AccountDocumentKind, AccountTopUpDirection};

/// The settings of papers as the registry gives them.
#[derive(Clone, Debug)]
pub struct PaperRules {
    /// The languages of the institution, its own first.
    pub languages: Vec<Language>,
    /// `account.documentKeep`.
    pub document_keep: Duration,
    /// `account.monthlyDay`.
    pub monthly_day: u32,
    /// `account.miniStatementCount`.
    pub mini_count: u32,
    /// `account.miniStatementPerDay`.
    pub mini_per_day: u32,
    /// The most entries of one statement; a longer one is not made.
    pub most_entries: u32,
    /// The institution as a receive code names it.
    pub institution: String,
    /// `account.verifyBaseUrl`.
    pub verify_base: String,
    /// The time that the making of one paper may take, and that nobody else begins it.
    pub work: Duration,
    /// The time after a failed attempt; it grows with each.
    pub again: Duration,
}

impl PaperRules {
    /// The same within the bounds of the module document.
    #[must_use]
    pub fn bounded(self) -> Self {
        let day = Duration::from_hours(24);
        Self {
            document_keep: self
                .document_keep
                .clamp(day.saturating_mul(7), day.saturating_mul(3653)),
            monthly_day: self.monthly_day.clamp(1, 28),
            mini_count: self.mini_count.clamp(3, 10),
            mini_per_day: self.mini_per_day.min(20),
            ..self
        }
    }
}

/// Who holds an account, as it is shown to someone who pays into it. Never logged.
pub struct Holder {
    /// The whole number of the account.
    pub number: Personal<String>,
    /// The name of the holder.
    pub name: Personal<String>,
    /// The account can receive money now.
    pub receives: bool,
}

/// What a paper says and how it looks.
pub struct Sheet<'a> {
    /// Kind of the paper.
    pub kind: AccountDocumentKind,
    /// Everything that it prints, amounts as text. It holds names and must not be logged.
    pub content: &'a Value,
    /// The address of its QR code. It names nobody (ACC-042).
    pub address: &'a str,
    /// The short code beside it.
    pub short_code: &'a str,
    /// Its language.
    pub language: &'a Language,
    /// What [`Papers::protect`] has made of the password.
    pub protection: Option<&'a [u8]>,
}

/// The fee of a letter, or the price of a top-up, as `movement.Quote` has given it.
#[derive(Clone, Copy, Debug)]
pub struct Quoted {
    /// The quote.
    pub quote: QuoteId,
    /// The amount without the fee; for a letter the fee itself.
    pub amount: Money,
    /// The fee of a top-up; for a letter zero.
    pub fee: Money,
    /// The quote ends.
    pub ends_at: Instant,
}

/// What became of a quote for a letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Charged {
    /// Nobody has submitted it yet.
    Waiting,
    /// The fee is reserved by this movement.
    Reserved(MovementId),
    /// It was refused, or it has ended.
    Refused,
}

/// What is to be done with a reserved fee.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeeOrder {
    /// The letter is made: book it.
    Book,
    /// The letter will not be made: end the reservation.
    Release,
}

/// A top-up between a wallet and a linked bank account of one party.
#[derive(Clone, Copy)]
pub struct TopUp<'a> {
    /// Whose accounts.
    pub party: PartyId,
    /// The wallet.
    pub wallet: &'a str,
    /// The core reference of the bank account. Never logged.
    pub bank: &'a str,
    /// Which way the money goes.
    pub direction: AccountTopUpDirection,
    /// How much.
    pub amount: Money,
    /// The key of the request: the same key gives the same quote.
    pub key: &'a str,
}

/// The other parts that papers, sharing and top-ups need. No answer is [`crate::SourceDown`]
/// and never a yes.
pub trait Papers: Send + Sync {
    /// The settings.
    fn rules(&self) -> PaperRules;
    /// The booked balance of the ledger or core at two times, the later one last. It is read
    /// from the source itself, never from the index of this module (ACC-051).
    fn bounds<'a>(
        &'a self,
        target: Target<'a>,
        from: Instant,
        to: Instant,
    ) -> Asking<'a, (Money, Money)>;
    /// Who holds an account that this party has.
    fn holder<'a>(&'a self, party: PartyId, target: Target<'a>) -> Asking<'a, Holder>;
    /// Makes of a password what a PDF needs to be opened with it, and from which nobody can
    /// read it. Only this is stored.
    fn protect<'a>(&'a self, password: &'a Personal<String>) -> Asking<'a, Vec<u8>>;
    /// A PDF from exactly the content, sealed with the document key of the institution by a
    /// role that may sign.
    fn make<'a>(&'a self, sheet: Sheet<'a>) -> Asking<'a, Vec<u8>>;
    /// Keeps a file under this name and gives its reference. The same name holds the same bytes.
    fn keep<'a>(&'a self, name: &'a str, file: &'a [u8]) -> Asking<'a, String>;
    /// The bytes of a kept file.
    fn fetch<'a>(&'a self, object: &'a str) -> Asking<'a, Vec<u8>>;
    /// Deletes a file; one that is gone is deleted.
    fn remove<'a>(&'a self, object: &'a str) -> Asking<'a, ()>;
    /// `movement.Quote` of the type `fee` with `service_step` for a letter; none if it is free.
    fn charge<'a>(
        &'a self,
        party: PartyId,
        account: Target<'a>,
        kind: AccountDocumentKind,
        paper: &'a str,
    ) -> Asking<'a, Option<Quoted>>;
    /// What became of this quote.
    fn charged(&self, quote: QuoteId) -> Asking<'_, Charged>;
    /// `movement.ReportResult` for the fee of a letter. True when it is done, also when it was
    /// done before; false when it can never be done.
    fn settle<'a>(
        &'a self,
        paper: &'a str,
        movement: MovementId,
        order: FeeOrder,
    ) -> Asking<'a, bool>;
    /// `movement.Quote` of `bank_transfer_in` or `bank_transfer_out`.
    fn top_up<'a>(&'a self, top_up: TopUp<'a>) -> Asking<'a, Quoted>;
    /// Tells staff that a paper was not made.
    fn alert<'a>(&'a self, paper: &'a str) -> Asking<'a, ()>;
}
