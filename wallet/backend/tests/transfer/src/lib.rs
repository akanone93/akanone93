// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The ports of `transfers` over the real modules. The later program takes this code over.
//! What has no operation in its module stays refused: it answers [`Down`].

mod mandates;
mod missing;
mod parts;
mod quote;

use std::sync::Arc;

use kit_contract::Confirmation;
use kit_contract::{Admitted, Call, Declared, Module, Principal};
use kit_db::Database;
use kit_ids::MandateId;
use kit_ids::{CellId, Instant};
use movement::{Engine, MovementQuote};
use parties::Parties;
use payment::Receivers;
use wallets::NativeWallets;

/// Holds the engine of movements for as long as the adapters live.
pub trait Host: Send + Sync {
    /// The engine.
    fn engine(&self) -> &Engine;
}

/// Compares a name, the second text, with the registered one of this person.
pub type Compared = dyn Fn(&str, &str) -> transfers::Checked + Send + Sync;

/// What [`Real`] is made of.
pub struct RealParts<H, F> {
    /// The engine of movements.
    pub host: H,
    /// The parties and their vault.
    pub parties: Parties,
    /// The database role of `parties`.
    pub people: Database,
    /// The wallets.
    pub wallets: NativeWallets,
    /// The database role of the engine.
    pub engine: Database,
    /// Phone numbers and first wallets of persons.
    pub receivers: Arc<Receivers>,
    /// The cell.
    pub cell: CellId,
    /// The end of a call that starts now.
    pub deadline: Arc<dyn Fn() -> Instant + Send + Sync>,
    /// Is told each quote of `movement`: the app signs its content.
    pub quoted: Arc<dyn Fn(&MovementQuote) + Send + Sync>,
    /// What the app confirmed for the next mandate: its ID and the confirmation. `transfers`
    /// hands on the approval only, and `movement.PutMandate` needs both.
    pub mandated: Arc<dyn Fn() -> Option<(MandateId, Confirmation)> + Send + Sync>,
    /// Compares a name with the registered one of a person. `parties` has no operation that does.
    pub compared: Arc<Compared>,
    /// The bank network, the partner abroad, settings and calendar.
    pub foreign: Arc<F>,
}

/// Everything around `transfers`, over the real modules.
pub struct Real<H, F> {
    parts: RealParts<H, F>,
    quotes: missing::KeptQuotes,
    mandates: missing::KeptMandates,
    numbers: missing::KeptNumbers,
}

impl<H, F> Real<H, F> {
    /// The adapters over these parts.
    pub fn new(parts: RealParts<H, F>) -> Self {
        Self {
            parts,
            quotes: missing::KeptQuotes::default(),
            mandates: missing::KeptMandates::default(),
            numbers: missing::KeptNumbers::default(),
        }
    }

    /// A call of `transfers` itself; the called module decides whether it may.
    fn own<O: Declared>(&self) -> Option<Admitted<O>> {
        let purpose = Module::Transfers.purposes().first()?;
        let principal = Principal::module(self.parts.cell, Module::Transfers, purpose)?;
        Admitted::check(&Call::new(principal, (self.parts.deadline)())).ok()
    }

    /// As [`Self::own`], with the key that makes a repeat the same call.
    fn own_keyed<O: Declared>(&self, key: [u8; 16]) -> Option<Admitted<O>> {
        let purpose = Module::Transfers.purposes().first()?;
        let principal = Principal::module(self.parts.cell, Module::Transfers, purpose)?;
        let call = Call::new(principal, (self.parts.deadline)()).with_key(quote::key_text(key)?);
        Admitted::check(&call).ok()
    }
}
