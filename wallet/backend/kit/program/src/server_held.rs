// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The gate of the stop orders, between admission and the module.

use connectrpc::ConnectError;
use kit_contract::{Door, Operation};
use kit_errors::Class;

use super::{Served, refusal};
use crate::admission::Admission;
use crate::ground::{Asked, Audit, Told};

impl<D, F, A> Served<F, A>
where
    D: Door + 'static,
    F: Fn(Asked) -> D + Send + Sync + 'static,
    A: Audit,
{
    /// Refuses what a stop order holds, and records it.
    pub(super) async fn obeying(
        &self,
        asked: &Asked,
        operation: &'static Operation,
        admission: Admission,
    ) -> Result<Admission, ConnectError> {
        let principal = admission.call.principal();
        let party = principal.party().map(|id| id.to_string());
        let Some(class) = self.audit.held(operation, party.as_deref()) else {
            return Ok(admission);
        };
        let told = Told {
            operation: Some(operation),
            module: None,
            refused: Some(class),
        };
        let recorded = self.audit.record(asked, told).await;
        Err(refusal(if recorded { class } else { Class::Unavailable }))
    }
}
