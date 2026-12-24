// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Customer views (`OPS-013` to `OPS-020`).

use kit_contract::Principal;
use kit_ids::{PartyId, StaffId};

use crate::OpsError;
use crate::fault::Fault;
use crate::module::OpsModule;
use crate::peers::Peers;

impl<P: Peers> OpsModule<P> {
    /// Refuses unless the person holds a live view of the party.
    #[expect(
        clippy::unused_self,
        reason = "no view exists yet, so every party is refused"
    )]
    pub(crate) fn require_view(&self, _: &Principal, _: StaffId, _: PartyId) -> Result<(), Fault> {
        Err(Fault::Own(OpsError::ViewReasonInvalid))
    }
}
