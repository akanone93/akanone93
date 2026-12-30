// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The events of staff.md §7, each written in the transaction of its change.

use kit_contract::Code;
use kit_db::Tx;
use kit_ids::{CredentialId, SessionId, StaffId};

use crate::fault::Fault;
use crate::{StaffEvent, StaffKeyChanged, StaffPersonChanged, StaffPersonState, StaffSessionEnded};

kit_events::published!(StaffEvent: source = "staff", module = crate::Storage, subscribers = []);

/// A word of the program as a code.
pub(crate) fn code(word: &str) -> Result<Code, Fault> {
    Code::parse(word).map_err(|_| Fault::Damaged)
}

pub(crate) async fn tell(
    tx: &mut Tx<'_>,
    subject: impl core::fmt::Display + Send,
    event: StaffEvent,
) -> Result<(), Fault> {
    kit_events::write(tx, subject, &event).await?;
    Ok(())
}

pub(crate) async fn session_ended(
    tx: &mut Tx<'_>,
    (person, session): (StaffId, SessionId),
    cause: &str,
) -> Result<(), Fault> {
    let event = StaffEvent::SessionEnded(StaffSessionEnded {
        person_id: person,
        cause_code: code(cause)?,
    });
    tell(tx, session, event).await
}

pub(crate) async fn person_changed(
    tx: &mut Tx<'_>,
    person: StaffId,
    (old, new): (Option<StaffPersonState>, StaffPersonState),
    by: &str,
) -> Result<(), Fault> {
    let event = StaffEvent::PersonChanged(StaffPersonChanged {
        person_id: person,
        old_state: old,
        new_state: new,
        changed_by: code(by)?,
    });
    tell(tx, person, event).await
}

pub(crate) async fn key_changed(
    tx: &mut Tx<'_>,
    (person, key): (StaffId, CredentialId),
    change: &str,
) -> Result<(), Fault> {
    let event = StaffEvent::KeyChanged(StaffKeyChanged {
        person_id: person,
        key_id: key,
        change: code(change)?,
    });
    tell(tx, person, event).await
}
