// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The part of a module in a copy of a person's data (`CNS-045`, `CNS-047`).

use core::pin::Pin;

use kit_db::Context;
use kit_ids::PartyId;
use serde_json::Value;

/// What a module holds about one person.
pub trait PersonalData: Send + Sync {
    /// The rows of this person alone, as JSON; another person appears only as the person
    /// already sees them. Nothing if the module cannot give all of it: a part that is cut
    /// short is never a part.
    fn personal_part<'a>(
        &'a self,
        context: &'a mut Context,
        party: PartyId,
    ) -> Pin<Box<dyn Future<Output = Option<Value>> + Send + 'a>>;
}
