// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the module needs from others. Every other part may be hostile or silent: an answer that
//! does not come is `None` and is never read as a yes.

use core::future::Future;
use core::pin::Pin;
use std::sync::Arc;

use kit_ids::{DeviceId, PartyId};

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
}

/// Which app store a device has its app from.
pub trait Stores: Send + Sync {
    /// The store, or nothing where it is not known.
    fn store(&self, device: DeviceId) -> Later<'_, Option<String>>;
}
