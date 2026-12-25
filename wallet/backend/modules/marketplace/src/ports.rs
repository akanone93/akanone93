// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the marketplace needs from others. It reaches `parties`, `merchants`, `business`,
//! `operations` and the platform only through these traits, and believes none of them where
//! the answer is missing: unknown is refused.

use kit_contract::shared::queue::QueueItem;
use kit_contract::{Code, Hash};
use kit_db::{DbError, Tx, Work};
use kit_ids::{MiniAppId, PartyId, ShopId};

use crate::{Campaigns, Consents, Engine, MarketAutomaticCheck, Notices, People};

/// Nobody could be asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unavailable;

/// How an organisation stands with `parties`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Onboarded and in good order.
    Active,
    /// Restricted.
    Restricted,
    /// Closed.
    Closed,
    /// Not onboarded, or not known.
    Unknown,
}

/// What `parties` and `merchants` say about an organisation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Organisation {
    /// Its standing.
    pub standing: Standing,
    /// The shop of its active merchant account, if it has one (`MKT-004`).
    pub shop: Option<ShopId>,
}

/// A version that waits for the automatic checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Submitted {
    /// The mini app.
    pub mini_app: MiniAppId,
    /// Its version.
    pub version: u32,
    /// Hash of what would be served.
    pub artifact: String,
    /// The allow-list.
    pub addresses: Vec<String>,
    /// The device functions.
    pub capabilities: Vec<String>,
}

/// Something that staff must look at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alert {
    /// What happened.
    pub reason: &'static str,
    /// The partner or mini app.
    pub subject: String,
}

/// What is asked outside the database, never inside a transaction.
pub trait Outside: Consents + People + Notices + Engine + Campaigns + Send + Sync {
    /// Standing and merchant account of an organisation.
    fn organisation(&self, organisation: PartyId) -> Work<'_, Organisation, Unavailable>;
    /// The age of a person in years; nothing if it is not known.
    fn age(&self, person: PartyId) -> Work<'_, Option<u32>, Unavailable>;
    /// The automatic checks of the platform (`MKT-014`).
    fn check<'a>(
        &'a self,
        version: &'a Submitted,
    ) -> Work<'a, Vec<(MarketAutomaticCheck, bool)>, Unavailable>;
    /// The hash of what the platform serves as this version (`MKT-017`).
    fn served(&self, mini_app: MiniAppId, version: u32) -> Work<'_, Option<Hash>, Unavailable>;
}

/// The modules that share the database: `business` and `operations`.
pub trait Company: Send + Sync {
    /// Whether the person holds the right for the organisation (business.md §10.2).
    fn holds<'a>(
        &'a self,
        organisation: PartyId,
        person: PartyId,
        right: &'static str,
    ) -> Work<'a, bool, Unavailable>;
    /// Puts work for staff into its queue, in the transaction in which the reason arises.
    fn queue<'t>(&'t self, tx: &'t mut Tx<'_>, item: &'t QueueItem) -> Work<'t, (), DbError>;
    /// Tells staff at once, in the transaction of the reason.
    fn alert<'t>(&'t self, tx: &'t mut Tx<'_>, alert: Alert) -> Work<'t, (), DbError>;
}

/// The reason code of an event or an item.
pub(crate) fn code(text: &str) -> Option<Code> {
    Code::parse(text).ok()
}
