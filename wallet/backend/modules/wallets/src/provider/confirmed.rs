// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who has confirmed a change, read from the evidence of the call and never from the request
//! (`WAL-041`). One confirmation can be handed on by a module that carries it; the kept
//! confirmations of several persons are believed only from `movement`, which has checked each
//! with the request layer and binds them to one content.

use kit_contract::{Admitted, Declared, Evidence, Module};
use kit_ids::PartyId;

/// The persons who have confirmed.
pub(crate) fn confirmed<O: Declared>(admitted: &Admitted<O>) -> Vec<PartyId> {
    let principal = admitted.principal();
    if principal.calling_module() == Some(Module::Movement) && !principal.kept().is_empty() {
        return principal.kept().iter().map(|one| one.party).collect();
    }
    match admitted.evidence() {
        Evidence::HandedOn(person, _) => vec![*person],
        _ => Vec::new(),
    }
}
