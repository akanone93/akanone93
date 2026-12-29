// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who reads and with which PIN, also on USSD (SAV-069).

use kit_contract::{Admitted, Caller, Channel, Declared};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::SavingsModule;
use crate::common::person;
use crate::fault::{Fault, NOT_FOUND};
use crate::ports::Outside;

/// Whose objects a read shows: all to staff, else those of the person.
pub(crate) fn reader<T: Declared>(admitted: &Admitted<T>) -> Result<Option<PartyId>, Fault> {
    if admitted.principal().caller() == Caller::Staff {
        return Ok(None);
    }
    person(admitted).map(Some)
}

/// Whose objects a list shows: of staff the named party, of a person only their own.
pub(crate) fn listed<T: Declared>(
    admitted: &Admitted<T>,
    named: Option<PartyId>,
) -> Result<PartyId, Fault> {
    match (reader(admitted)?, named) {
        (None, Some(party)) => Ok(party),
        (Some(own), None) => Ok(own),
        (Some(own), Some(party)) if own == party => Ok(own),
        _ => Err(NOT_FOUND),
    }
}

impl<O: Outside> SavingsModule<O> {
    /// On USSD a balance stands on a private page: the PIN of this session opened it
    /// (`IDN-111`). Nobody answering is a refusal.
    pub(crate) async fn balances_open<T: Declared>(
        &self,
        admitted: &Admitted<T>,
    ) -> Result<(), Fault> {
        if admitted.principal().channel() != Channel::Ussd {
            return Ok(());
        }
        let party = person(admitted)?;
        self.boundaries.step_boundary(Boundary::new(
            "savings.ReadBalance",
            "private_pages",
            Moment::BeforeSending,
        ));
        if self.outside.private_pages(party).await? {
            return Ok(());
        }
        Err(GeneralError::ApprovalRequired.into())
    }

    /// On USSD a vote carries its own PIN, verified for this approval and content alone.
    pub(crate) async fn pin_of_vote<T: Declared>(
        &self,
        admitted: &Admitted<T>,
        party: PartyId,
    ) -> Result<(), Fault> {
        if admitted.principal().channel() != Channel::Ussd {
            return Ok(());
        }
        let missing = || Fault::General(GeneralError::ApprovalRequired);
        let approved = admitted.evidence().approval().ok_or_else(missing)?;
        self.boundaries.step_boundary(Boundary::new(
            "savings.CastVote",
            "pin",
            Moment::BeforeSending,
        ));
        let verified = self
            .outside
            .ussd_pin(party, approved.id(), approved.content().as_str());
        if verified.await? {
            return Ok(());
        }
        Err(missing())
    }
}
