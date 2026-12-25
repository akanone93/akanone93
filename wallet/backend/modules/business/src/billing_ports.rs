// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What invoices and collections need from others: private texts and customers, `wallets`,
//! `movement`, `tax_documents`, documents and messages. No answer is never a yes.

use kit_db::Work;
use kit_ids::{Instant, MovementId, PartyId, WalletId};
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

/// The others of invoices and collections. Every call that changes something gives the same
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
    /// Has the PDF made in the look of the company by the part `worker`, and puts the invoice
    /// into the inbox of the customer where asked (`BUS-072`).
    fn hand_out<'a>(
        &'a self,
        organisation: PartyId,
        invoice: &'a str,
        by_message: bool,
    ) -> Work<'a, (), Unavailable>;
    /// Sends a notice to its payer.
    fn notify<'a>(&'a self, notice: &'a Notice) -> Work<'a, (), Unavailable>;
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
}
