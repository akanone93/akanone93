// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The protections that the declaration of an operation names (`PLT-005`, `PLT-082`). A
//! setting of the platform can only add to them: there is no setting that takes one away.

use kit_contract::{Access, Approval, Assurance, Caller, Operation};
use kit_errors::GeneralError;
use kit_request::{EdgePart, Part, belongs};
use serde_json::Value;

/// Whether `api` carries the operation at all: the call table lets it reach the module, and a
/// person or somebody who is not signed in may call it.
#[must_use]
pub fn reachable(operation: &Operation) -> bool {
    let person = |access: &Access| access.caller.is_person() || access.caller == Caller::Public;
    belongs(operation.full_name, operation, Part::Edge(EdgePart::Api))
        && operation.access.iter().any(person)
}

/// What a call shows.
#[derive(Clone, Copy)]
pub struct Shown<'a> {
    /// The role of the checked pass; nothing before sign-in.
    pub role: Option<Caller>,
    /// Whether the person of the pass has signed in.
    pub signed_in: bool,
    /// The level of the device; nothing if nobody has stated it.
    pub level: Option<Assurance>,
    /// The content.
    pub content: &'a [u8],
}

/// The row of the declaration that counts for this caller.
fn row(operation: &Operation, role: Option<Caller>) -> Result<&Access, GeneralError> {
    let of = |caller| operation.access.iter().find(|a| a.caller == caller);
    let own = role.filter(|r| r.is_person()).and_then(of);
    match own.or_else(|| of(Caller::Public)) {
        Some(access) => Ok(access),
        None if role.is_none() => Err(GeneralError::NotAuthenticated),
        None => Err(GeneralError::NotAllowed),
    }
}

fn confirms(word: Approval) -> bool {
    matches!(word, Approval::Approve | Approval::ApprovePlus)
}

/// Refuses a call that lacks a protection. `floor` can raise the declared level and never
/// lower it.
///
/// # Errors
/// `WLT-0005`, `WLT-0003`, `WLT-0015` or `WLT-0012`, for what is missing.
pub fn demand(
    operation: &Operation,
    shown: &Shown<'_>,
    floor: Assurance,
) -> Result<(), GeneralError> {
    if !reachable(operation) {
        return Err(GeneralError::NotAllowed);
    }
    let access = row(operation, shown.role)?;
    let signs_in = |word| word == Approval::Session || confirms(word);
    if access.needs.iter().copied().any(signs_in) && !shown.signed_in {
        return Err(GeneralError::NotAuthenticated);
    }
    let need = operation.assurance.max(floor);
    if shown.level.is_none_or(|level| level < need) {
        return Err(GeneralError::AssuranceTooLow);
    }
    // Where the declaration names no field, only the acting part can see the confirmation.
    let field = operation.confirmation;
    if access.needs.iter().copied().any(confirms) && !field.is_empty() {
        let content: Value =
            serde_json::from_slice(shown.content).map_err(|_| GeneralError::ApprovalRequired)?;
        if content.get(field).is_none_or(Value::is_null) {
            return Err(GeneralError::ApprovalRequired);
        }
    }
    Ok(())
}
