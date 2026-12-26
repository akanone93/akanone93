// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module and what it reaches.

use std::sync::Arc;

use kit_flow::Boundaries;
use kit_ids::{Clock, Random};

use crate::ports::{
    Assess, Bureau, Calendar, Catalogue, Consent, Documents, History, Lender, Movements, Notices,
    Parties, Reminders, Risk, Signals, Staff, Stores,
};

/// What the module reaches outside its database.
pub struct Parts {
    /// The key of invitation codes, from the secrets of the installation.
    pub codes: Arc<crate::CodeKey>,
    /// Products and settings.
    pub catalogue: Arc<dyn Catalogue>,
    /// Parties and their rights.
    pub parties: Arc<dyn Parties>,
    /// The app stores of devices.
    pub stores: Arc<dyn Stores>,
    /// Consents.
    pub consent: Arc<dyn Consent>,
    /// The risk decision.
    pub risk: Arc<dyn Risk>,
    /// The credit bureau.
    pub bureau: Arc<dyn Bureau>,
    /// Movements of a party.
    pub history: Arc<dyn History>,
    /// Messages.
    pub notices: Arc<dyn Notices>,
    /// Reminders and messages of arrears.
    pub reminders: Arc<dyn Reminders>,
    /// What a decision is made of.
    pub assess: Arc<dyn Assess>,
    /// The lender of the `connected` mode.
    pub lender: Arc<dyn Lender>,
    /// What a person has to look at.
    pub signals: Arc<dyn Signals>,
    /// The staff.
    pub staff: Arc<dyn Staff>,
    /// Fact sheets and contracts.
    pub documents: Arc<dyn Documents>,
    /// `movement`, which moves the money.
    pub movements: Arc<dyn Movements>,
    /// Business days.
    pub calendar: Arc<dyn Calendar>,
    /// Random values for IDs.
    pub random: Arc<dyn Random>,
    /// The time.
    pub clock: Arc<dyn Clock>,
}

/// The module over its database.
#[derive(Clone)]
pub struct LendingModule {
    pub(crate) outside: Arc<Parts>,
    pub(crate) boundaries: Boundaries,
}

impl LendingModule {
    /// The module with what it reaches.
    #[must_use]
    pub fn new(parts: Parts) -> Self {
        Self {
            outside: Arc::new(parts),
            boundaries: Boundaries::default(),
        }
    }

    /// The same, telling a test of each step boundary.
    pub fn watched_by(&mut self, boundaries: Boundaries) {
        self.boundaries = boundaries;
    }
}
