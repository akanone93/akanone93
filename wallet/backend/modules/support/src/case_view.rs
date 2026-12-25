// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A stored complaint, its IDs and how the interface shows it.

use kit_contract::{Code, EntityRef, Token};
use kit_db::{At, RowId};
use kit_ids::{ComplaintId, MovementId, MovementReference, PartyId};

use crate::fault::Fault;
use crate::queries::ComplaintRow;
use crate::{
    SupportComplaint, SupportComplaintState, SupportOutcome, SupportSource, SupportStatement,
    SupportUnit,
};

/// A stored complaint as the queries give it.
pub(crate) struct CaseRow {
    pub(crate) id: RowId,
    pub(crate) number: String,
    pub(crate) owner: String,
    pub(crate) party: RowId,
    pub(crate) source: String,
    pub(crate) category: String,
    pub(crate) movement: Option<RowId>,
    pub(crate) state: String,
    pub(crate) level: i32,
    pub(crate) received: At,
    pub(crate) due: At,
    pub(crate) unit: String,
    pub(crate) outcome: Option<String>,
    pub(crate) assigned: bool,
    pub(crate) about_staff: Option<String>,
    pub(crate) about_team: Option<String>,
}

pub(crate) fn case_row(id: ComplaintId) -> RowId {
    RowId::new(id.to_bytes())
}

pub(crate) fn complaint_id(row: RowId) -> Result<ComplaintId, Fault> {
    ComplaintId::from_bytes(*row.as_bytes()).map_err(|_| Fault::Damaged("complaint"))
}

pub(crate) fn party_of(row: RowId) -> Result<PartyId, Fault> {
    PartyId::from_bytes(*row.as_bytes()).map_err(|_| Fault::Damaged("party"))
}

pub(crate) fn number_of(text: &str) -> Result<Token, Fault> {
    Token::parse(text).map_err(|_| Fault::Damaged("number"))
}

/// A stored number as events hold it.
pub(crate) fn reference_of(text: &str) -> Result<MovementReference, Fault> {
    MovementReference::parse(text).map_err(|_| Fault::Damaged("number"))
}

/// An entity ID as a reference of the queue and of lists.
pub(crate) fn entity(id: ComplaintId) -> Result<EntityRef, Fault> {
    EntityRef::parse(&id.to_string()).map_err(|_| Fault::Damaged("id"))
}

pub(crate) fn case_of_row(row: ComplaintRow) -> CaseRow {
    let (
        id,
        number,
        owner,
        party,
        source,
        category,
        movement,
        state,
        level,
        received,
        due,
        unit,
        outcome,
        assigned,
        about_staff,
        about_team,
    ) = row;
    CaseRow {
        id,
        number,
        owner,
        party,
        source,
        category,
        movement,
        state,
        level,
        received,
        due,
        unit,
        outcome,
        assigned,
        about_staff,
        about_team,
    }
}

/// The state as the interface knows it: a case that was raised before anybody took it still
/// stands as received.
pub(crate) fn state_of(row: &CaseRow) -> Result<SupportComplaintState, Fault> {
    Ok(match row.state.as_str() {
        "received" => SupportComplaintState::Received,
        "escalated" if !row.assigned => SupportComplaintState::Received,
        "checking" | "escalated" | "reopened" => SupportComplaintState::InProgress,
        "waiting_customer" => SupportComplaintState::WaitingCustomer,
        "answered" => SupportComplaintState::Answered,
        "closed" => SupportComplaintState::Closed,
        _ => return Err(Fault::Damaged("state")),
    })
}

pub(crate) fn view(
    row: &CaseRow,
    answers: Vec<SupportStatement>,
) -> Result<SupportComplaint, Fault> {
    let damaged = || Fault::Damaged("complaint");
    let state = state_of(row)?;
    let ended = matches!(row.state.as_str(), "answered" | "closed");
    let outcome = row.outcome.as_deref().filter(|_| ended);
    let movement = row.movement.map(|m| MovementId::from_bytes(*m.as_bytes()));
    Ok(SupportComplaint {
        complaint_id: complaint_id(row.id)?,
        number: number_of(&row.number)?,
        party_id: party_of(row.party)?,
        source: SupportSource::of(&row.source).ok_or_else(damaged)?,
        category: Code::parse(&row.category).map_err(|_| damaged())?,
        movement_id: movement.transpose().map_err(|_| damaged())?,
        state,
        level: u32::try_from(row.level).map_err(|_| damaged())?,
        received_at: row.received.0,
        due_at: row.due.0,
        unit: SupportUnit::of(&row.unit).ok_or_else(damaged)?,
        outcome: outcome
            .map(|o| SupportOutcome::of(o).ok_or_else(damaged))
            .transpose()?,
        answers,
    })
}
