// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What invoices and collections need from others: private texts and customers, `wallets`,
//! `movement`, `tax_documents`, documents and messages. No answer is never a yes.

use kit_db::Work;
use kit_ids::{CalendarDate, Instant, MovementId, PartyId, WalletId};
use kit_money::{Currency, Money};

use crate::Unavailable;

/// A movement that brought money to an account, as the engine says it now.
#[derive(Clone, Debug)]
pub struct Incoming {
    /// The account that received.
    pub wallet: WalletId,
    /// The amount.
    pub amount: Money,
    /// The reference that the payer wrote.
    pub reference: Option<String>,
    /// When it came.
    pub received_at: Instant,
    /// The reason, where it was returned or reversed.
    pub returned: Option<String>,
}

/// What `taxes.documents` says of a kind of document (`BUS-086`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaxRule {
    /// The kind is not named.
    NotRequired,
    /// Registered before it is handed out.
    Before,
    /// Handed out first and registered within the period of the pack.
    Later,
}

/// What the authority gives a registered document.
#[derive(Clone, Debug)]
pub struct Authority {
    /// Number of the authority.
    pub number: String,
    /// Signature of the authority.
    pub signature: String,
    /// Code of the authority.
    pub code: String,
}

/// A reminder or a change that one payer is told; it names only the own item (`BUS-082`).
#[derive(Clone, Debug)]
pub struct Notice {
    /// The same for every attempt.
    pub id: String,
    /// `reminder` or `changed`.
    pub kind: String,
    /// The company.
    pub organisation: String,
    /// Customer or payer.
    pub payer: String,
    /// Invoice or collection.
    pub item: String,
    /// Line of a collection; 0 for an invoice.
    pub line: i32,
    /// Payment reference.
    pub reference: String,
    /// Open amount.
    pub open: Money,
}

/// One booking of a statement.
#[derive(Clone, Debug)]
pub struct Entry {
    /// The entry in the ledger.
    pub id: String,
    /// Business day.
    pub date: CalendarDate,
    /// Minor units; below zero where money left.
    pub units: i64,
    /// Reference of the movement.
    pub reference: String,
    /// What the statement of the account says.
    pub text: String,
}

/// The bookings of an account in a period, as `wallet.ListEntries` shows them.
#[derive(Clone, Debug)]
pub struct Statement {
    /// Currency of the account.
    pub currency: Currency,
    /// Balance before the first day.
    pub opening: i64,
    /// Balance after the last day.
    pub closing: i64,
    /// Every booking of the period.
    pub entries: Vec<Entry>,
}

/// One delivery to the system of a company through the connector `file_delivery`.
#[derive(Debug)]
pub struct Parcel<'a> {
    /// The same for every attempt.
    pub id: &'a str,
    /// The company.
    pub organisation: PartyId,
    /// `sftp` or `webhook`.
    pub target: &'a str,
    /// Secret reference of the address.
    pub address_ref: &'a str,
    /// Secret reference of the key with which the connector signs.
    pub key_ref: &'a str,
    /// The file.
    pub content: &'a [u8],
}

/// The others of invoices, collections and statements. Every call that changes something gives the same
/// result when it is repeated with the same ID.
pub trait Billing: Send + Sync {
    /// Whether every one of these references is a customer or a private text of the company.
    fn owns<'a>(
        &'a self,
        organisation: PartyId,
        references: &'a [String],
    ) -> Work<'a, bool, Unavailable>;
    /// The currency of an account.
    fn currency_of(&self, wallet: WalletId) -> Work<'_, Currency, Unavailable>;
    /// A movement as the engine holds it.
    fn payment(&self, movement: MovementId) -> Work<'_, Incoming, Unavailable>;
    /// The rule for `invoice` or `credit_note`.
    fn tax_rule(&self, organisation: PartyId, kind: &'static str)
    -> Work<'_, TaxRule, Unavailable>;
    /// Registers a document with the authority, once for each `id`.
    fn register<'a>(
        &'a self,
        organisation: PartyId,
        id: &'a str,
        content: &'a str,
    ) -> Work<'a, Authority, Unavailable>;
    /// Has the PDF made in the look of the company by the part `worker` from
    /// [`crate::forms::INVOICE`], and puts the invoice
    /// into the inbox of the customer where asked (`BUS-072`).
    fn hand_out<'a>(
        &'a self,
        organisation: PartyId,
        invoice: &'a str,
        by_message: bool,
    ) -> Work<'a, (), Unavailable>;
    /// Sends a notice to its payer.
    fn notify<'a>(&'a self, notice: &'a Notice) -> Work<'a, (), Unavailable>;
    /// The bookings of an account from the first to the last day.
    fn statement(
        &self,
        wallet: WalletId,
        from: CalendarDate,
        to: CalendarDate,
    ) -> Work<'_, Statement, Unavailable>;
    /// The statement as PDF, filled into [`crate::forms::STATEMENT`] from this content (JSON).
    fn pdf<'a>(&'a self, content: &'a str) -> Work<'a, Vec<u8>, Unavailable>;
    /// The balance of an account now.
    fn balance(&self, wallet: WalletId) -> Work<'_, Money, Unavailable>;
    /// Planned payments of an account: days from today and minor units.
    fn planned(&self, wallet: WalletId) -> Work<'_, Vec<(u16, i64)>, Unavailable>;
    /// Whether the connector may deliver to this address: never to an internal one.
    fn target_allowed<'a>(
        &'a self,
        organisation: PartyId,
        target: &'static str,
        address_ref: &'a str,
    ) -> Work<'a, bool, Unavailable>;
    /// Delivers a signed file.
    fn deliver<'a>(&'a self, parcel: &'a Parcel<'a>) -> Work<'a, (), Unavailable>;
    /// Tells the administrators that a delivery keeps failing.
    fn tell_administrators<'a>(
        &'a self,
        organisation: PartyId,
        delivery: &'a str,
    ) -> Work<'a, (), Unavailable>;
}

/// The others before they are joined: every question stays without an answer.
#[derive(Clone, Copy, Debug, Default)]
pub struct UnjoinedBilling;

fn silent<'a, T: Send + 'a>() -> Work<'a, T, Unavailable> {
    Box::pin(core::future::ready(Err(Unavailable)))
}

impl Billing for UnjoinedBilling {
    fn owns<'a>(&'a self, _: PartyId, _: &'a [String]) -> Work<'a, bool, Unavailable> {
        silent()
    }
    fn currency_of(&self, _: WalletId) -> Work<'_, Currency, Unavailable> {
        silent()
    }
    fn payment(&self, _: MovementId) -> Work<'_, Incoming, Unavailable> {
        silent()
    }
    fn tax_rule(&self, _: PartyId, _: &'static str) -> Work<'_, TaxRule, Unavailable> {
        silent()
    }
    fn register<'a>(
        &'a self,
        _: PartyId,
        _: &'a str,
        _: &'a str,
    ) -> Work<'a, Authority, Unavailable> {
        silent()
    }
    fn hand_out<'a>(&'a self, _: PartyId, _: &'a str, _: bool) -> Work<'a, (), Unavailable> {
        silent()
    }
    fn notify<'a>(&'a self, _: &'a Notice) -> Work<'a, (), Unavailable> {
        silent()
    }
    fn statement(
        &self,
        _: WalletId,
        _: CalendarDate,
        _: CalendarDate,
    ) -> Work<'_, Statement, Unavailable> {
        silent()
    }
    fn pdf<'a>(&'a self, _: &'a str) -> Work<'a, Vec<u8>, Unavailable> {
        silent()
    }
    fn balance(&self, _: WalletId) -> Work<'_, Money, Unavailable> {
        silent()
    }
    fn planned(&self, _: WalletId) -> Work<'_, Vec<(u16, i64)>, Unavailable> {
        silent()
    }
    fn target_allowed<'a>(
        &'a self,
        _: PartyId,
        _: &'static str,
        _: &'a str,
    ) -> Work<'a, bool, Unavailable> {
        silent()
    }
    fn deliver<'a>(&'a self, _: &'a Parcel<'a>) -> Work<'a, (), Unavailable> {
        silent()
    }
    fn tell_administrators<'a>(&'a self, _: PartyId, _: &'a str) -> Work<'a, (), Unavailable> {
        silent()
    }
}
