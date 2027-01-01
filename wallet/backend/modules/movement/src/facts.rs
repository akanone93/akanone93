// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `movement.GetForCase`: the facts of one movement that a case of support rests on (W-0037,
//! `SUP-060`, `SUP-071`, `SUP-093`) or a report of fraud (`TRS-052`): no charge, no note and no
//! name.

use kit_contract::{Admitted, Caller, Module, Principal};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;

use crate::engine::{Fault, row};
use crate::queries::{CaseFacts, ReversalState};
use crate::stored::{Stored, load};
use crate::{
    Engine, GetForCaseRequest, GetForCaseResponse, MovementEndpointKind, MovementFacts,
    MovementState, op,
};

/// The person below whose pass the module asks; nothing if it asks for itself, as after an
/// event. A person who stands for somebody else, or is none of the customers, gets no answer.
fn person(principal: &Principal) -> Result<Option<PartyId>, Fault> {
    let module = principal.caller() == Caller::System;
    match principal.party() {
        None if module => Ok(None),
        Some(party) if principal.acting_for().is_none() => Ok(Some(party)),
        _ => Err(Fault::General(GeneralError::NotAllowed)),
    }
}

/// What the database says beside the movement itself.
struct Beside {
    returned: bool,
    paid_before: bool,
    money_missing: bool,
}

async fn beside(tx: &mut Tx<'_>, stored: &Stored) -> Result<Beside, Fault> {
    let id = (row(stored.movement.movement_id.to_bytes()),);
    let back = tx.optional::<ReversalState>(id).await?;
    let whole = stored.movement.amount.minor_units();
    let found = tx.optional::<CaseFacts>(id).await?;
    let (paid_before, money_missing) = found.ok_or(Fault::Damaged("movement"))?;
    Ok(Beside {
        returned: back.is_some_and(|(back, ..)| back >= whole),
        paid_before,
        money_missing,
    })
}

fn facts(stored: &Stored, beside: &Beside, reference: bool) -> MovementFacts {
    let movement = &stored.movement;
    let (source, destination) = (movement.source.kind, movement.destination.kind);
    // The row of money from or to outside names our own customer on both sides.
    let ours = [MovementEndpointKind::Wallet, MovementEndpointKind::Merchant];
    MovementFacts {
        movement_id: movement.movement_id,
        movement_type: movement.movement_type.clone(),
        state: movement.state,
        outcome: movement.outcome,
        amount: movement.amount,
        payer_party_id: ours.contains(&source).then_some(stored.party),
        receiver_party_id: ours
            .contains(&destination)
            .then_some(stored.destination_party),
        source_kind: source,
        destination_kind: destination,
        created_at: movement.created_at,
        final_at: movement.final_at,
        returned: beside.returned,
        paid_before: beside.paid_before,
        money_missing: beside.money_missing,
        receiver_ref: movement.destination.reference.clone().filter(|_| reference),
    }
}

/// Whether the movement is one of this person. The receiver learns of it once the money has
/// arrived (`MOV-090`).
fn own(facts: &MovementFacts, person: PartyId) -> bool {
    facts.payer_party_id == Some(person)
        || (facts.receiver_party_id == Some(person) && facts.state == MovementState::Completed)
}

impl Engine {
    /// The facts of a movement for a case.
    ///
    /// # Errors
    /// `WLT-0004` for a movement that does not exist or is not one of the person.
    pub async fn get_for_case(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetForCase>,
        request: GetForCaseRequest,
    ) -> Result<GetForCaseResponse, Fault> {
        let principal = admitted.principal();
        let person = person(principal)?;
        let report = principal.calling_module() == Some(Module::Trust);
        let boundary = Boundary::new("movement.GetForCase", "read", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let facts = ctx
            .transaction_boxed(Cause::operation("movement.GetForCase"), |tx| {
                Box::pin(async move {
                    let Some(stored) = load(tx, request.movement_id).await? else {
                        return Ok::<_, Fault>(None);
                    };
                    let beside = beside(tx, &stored).await?;
                    Ok(Some(facts(&stored, &beside, report)))
                })
            })
            .await?;
        // Somebody else's movement and none at all are answered alike.
        let facts = facts.filter(|facts| person.is_none_or(|person| own(facts, person)));
        let facts = facts.ok_or(Fault::General(GeneralError::NotFound))?;
        Ok(GetForCaseResponse { facts })
    }
}
