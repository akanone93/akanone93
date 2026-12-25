// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `consent`, `parties`, `movement` and the partner's server, as far as the marketplace needs
//! them. An answer that does not come is never a yes.

use kit_contract::PersonalText;
use kit_db::Work;
use kit_ids::{PartnerId, PartyId};

use crate::{MarketProfile, MarketScope, Unavailable};

/// `consent`, for the purpose `partner_share` with the partner as receiver (`MKT-030`).
pub trait Consents: Send + Sync {
    /// `consent.Give`, once for each key; the reference of the record.
    fn give<'a>(
        &'a self,
        person: PartyId,
        partner: PartnerId,
        scope: MarketScope,
        key: &'a str,
    ) -> Work<'a, String, Unavailable>;
    /// `consent.Check` (`MKT-034`).
    fn consented(
        &self,
        person: PartyId,
        partner: PartnerId,
        scope: MarketScope,
    ) -> Work<'_, bool, Unavailable>;
}

/// `parties`, about persons and the names of organisations.
pub trait People: Send + Sync {
    /// Whether the customer is in good order now.
    fn in_order(&self, person: PartyId) -> Work<'_, bool, Unavailable>;
    /// The data of these scopes; more than asked is dropped.
    fn profile<'a>(
        &'a self,
        person: PartyId,
        scopes: &'a [MarketScope],
    ) -> Work<'a, MarketProfile, Unavailable>;
    /// The registered name of an organisation, if it is known.
    fn registered_name(&self, organisation: PartyId)
    -> Work<'_, Option<PersonalText>, Unavailable>;
}

/// What the server of a partner is told. It carries no data of a person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// `deletion` or `payment`.
    pub kind: String,
    /// The partner customer number or the request.
    pub subject: String,
    /// What happened.
    pub word: String,
}

/// The signed notices to partner servers.
pub trait Notices: Send + Sync {
    /// Sends it; `true` only when the partner has confirmed it.
    fn notify<'a>(&'a self, partner: PartnerId, notice: &'a Notice) -> Work<'a, bool, Unavailable>;
}
