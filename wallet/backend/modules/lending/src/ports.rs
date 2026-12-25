// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module needs from others. Every other part may be hostile or silent: an answer that
//! does not come is `None` and is never read as a yes.

use core::future::Future;
use core::pin::Pin;
use std::sync::Arc;

use kit_ids::{ApplicationId, DeviceId, PartyId};
use kit_money::Money;

use crate::product::Terms;

/// An answer to come.
pub type Later<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The products and settings, from `configuration`.
pub trait Catalogue: Send + Sync {
    /// What counts now.
    fn terms(&self) -> Later<'_, Option<Arc<Terms>>>;
}

/// What `parties` knows of a party.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    /// Whether it is `active`.
    pub active: bool,
    /// Age in full years of a person; none for an organisation.
    pub age: Option<u16>,
    /// Level.
    pub level: u8,
    /// Segments.
    pub segments: Vec<String>,
}

/// The answer of `party.CheckRight`.
#[derive(Debug)]
pub enum Right {
    /// The person holds the right.
    Held,
    /// Refused; passed on unchanged (LND-018).
    Refused(parties::PartyError),
    /// No answer.
    Unanswered,
}

/// `parties`, and whose an account is.
pub trait Parties: Send + Sync {
    /// The facts of a party.
    fn facts(&self, party: PartyId) -> Later<'_, Option<Facts>>;
    /// `party.CheckRight`: whether the person may act for the other party with this right.
    fn check_right(&self, person: PartyId, whom: PartyId, right: &'static str) -> Later<'_, Right>;
    /// Whether the borrower may have a payout to this wallet, account or merchant.
    fn owns_target<'a>(&'a self, borrower: PartyId, target: &'a str) -> Later<'a, Option<bool>>;
    /// The documents that the product still needs, or cannot read, by code; `refs` are those
    /// of the application.
    fn missing_documents<'a>(
        &'a self,
        borrower: PartyId,
        product: &'a str,
        refs: &'a [String],
    ) -> Later<'a, Option<Vec<String>>>;
}

/// Which app store a device has its app from.
pub trait Stores: Send + Sync {
    /// The store, or nothing where it is not known.
    fn store(&self, device: DeviceId) -> Later<'_, Option<String>>;
}

/// `consent`.
pub trait Consent: Send + Sync {
    /// `consent.Check`: whether the party consents to this purpose now.
    fn given(&self, party: PartyId, purpose: &'static str) -> Later<'_, Option<bool>>;
}

/// What `risk` is asked about.
#[derive(Clone, Copy, Debug)]
pub struct RiskAsk {
    /// Who would owe.
    pub borrower: PartyId,
    /// The application.
    pub application: ApplicationId,
    /// The asked amount.
    pub amount: Money,
}

/// The answer of `risk.Decide`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RiskAnswer {
    /// Nothing speaks against it.
    Allow,
    /// Refused.
    Refuse,
    /// Held for a person.
    Hold,
    /// The customer has to prove more.
    Challenge,
}

/// `risk`.
pub trait Risk: Send + Sync {
    /// `risk.Decide`; nothing where no answer comes in time.
    fn decide(&self, ask: RiskAsk) -> Later<'_, Option<RiskAnswer>>;
}

/// The connector `credit_bureau`.
pub trait Bureau: Send + Sync {
    /// `RequestReport`. The application is the key: a repeat asks for no second report.
    fn request_report(
        &self,
        application: ApplicationId,
        borrower: PartyId,
    ) -> Later<'_, Option<()>>;
}

/// Income and spending from the movements of a party, held for the decision.
pub trait History: Send + Sync {
    /// Reads them; asked only after consent to their assessment.
    fn read(&self, borrower: PartyId) -> Later<'_, Option<()>>;
}

/// `messages`.
pub trait Notices: Send + Sync {
    /// Sends one message that names each missing document. The application and the number are
    /// the key of the message. Whether it was taken.
    fn documents_missing<'a>(
        &'a self,
        application: ApplicationId,
        borrower: PartyId,
        number: i32,
        documents: &'a [String],
    ) -> Later<'a, bool>;
}
