// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Step 2 of the decision: does an order of the watch hold this back?

use proofs::{Instant, Restriction, Scope, ServiceLevel, Text, Word as _};

use super::order::Order;
use crate::people::KnownKeys;
use crate::refusal::GuardError;
use crate::request::PermitRequest;

/// An order that acts.
#[derive(Clone)]
pub struct Held {
    /// What it holds back.
    pub scope: Scope,
    /// How.
    pub restriction: Restriction,
    /// When it ends by itself, if the order says so.
    pub until: Option<Instant>,
}

/// All orders that act, with the service level of the cell.
#[derive(Clone)]
pub struct Stops {
    /// Service level of the cell.
    pub level: ServiceLevel,
    /// A number is missing: an order that the guard does not know may hold anything back.
    pub gap: bool,
    /// The orders that act.
    pub held: Vec<Held>,
}

impl Stops {
    fn acts(&self, scope: &Scope, restriction: Restriction, now: Instant) -> bool {
        self.held.iter().any(|held| {
            held.scope == *scope
                && held.restriction == restriction
                && held.until.is_none_or(|until| now < until)
        })
    }

    pub(crate) fn stopped(&self, scope: &Scope, now: Instant) -> bool {
        self.acts(scope, Restriction::Stop, now)
    }

    /// Whether an order asks for the reduced caps, for the cell or for something of this order.
    pub(crate) fn tightens(&self, order: &Order, now: Instant) -> bool {
        self.level != ServiceLevel::Normal
            || order
                .scopes()
                .iter()
                .any(|scope| self.acts(scope, Restriction::Tighten, now))
    }

    /// Refuses with `STOPPED` if a stop fits the instruction, a person or a key of its evidence.
    pub(crate) fn check(
        &self,
        order: &Order,
        request: &PermitRequest,
        registered: &KnownKeys,
        now: Instant,
    ) -> Result<(), GuardError> {
        let closed = ServiceLevel::Safe.is_wider_than(self.level);
        let mut scopes = order
            .scopes()
            .into_iter()
            .chain(signers(request, registered));
        if self.gap || closed || scopes.any(|scope| self.stopped(&scope, now)) {
            return Err(GuardError::Stopped);
        }
        Ok(())
    }
}

/// The keys that a request names.
pub(crate) fn keys(request: &PermitRequest) -> impl Iterator<Item = proofs::Hash> {
    request
        .evidence
        .iter()
        .flat_map(|evidence| evidence.confirmations())
        .filter_map(|confirmation| confirmation.key)
}

/// The scopes of those keys and of the persons who hold them, whatever the evidence is for.
pub(crate) fn signers(request: &PermitRequest, registered: &KnownKeys) -> Vec<Scope> {
    let mut scopes = Vec::new();
    for key in keys(request).map(|key| key.write()) {
        let holder = registered.get(&key).map(|known| known.party.clone());
        scopes.extend(holder.map(Scope::Party));
        scopes.extend(Text::read(&key).ok().map(Scope::Key));
    }
    scopes
}
