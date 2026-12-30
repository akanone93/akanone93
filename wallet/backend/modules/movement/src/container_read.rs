// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How a container and its items are read (MOV-081): the sums of each state, and its items one
//! by one, for the company that owns it.

use kit_contract::{Admitted, Caller, Declared, Module};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{BulkFileId, MovementId, PartyId};
use kit_money::{Currency, Money};

use crate::company::company;
use crate::containers::{CONTAINER, MODULE};
use crate::engine::{Fault, row};
use crate::queries::{ContainerLines, ContainerOf, ContainerSums, ItemsOf};
use crate::quote::code;
use crate::stored::{Stored, hash_of, id_of};
use crate::{
    Engine, GetContainerRequest, GetContainerResponse, MovementContainer, MovementContainerItem,
    MovementItemSum, MovementProofClass, MovementRelation, MovementState, op,
};

/// The most items that one answer lists.
const LINES: i64 = 500;

impl Engine {
    /// Number and sum of the items for each state, and the next items one by one.
    ///
    /// # Errors
    /// `NotFound` for a container that the company of the caller does not have.
    pub async fn get_container(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetContainer>,
        request: GetContainerRequest,
    ) -> Result<GetContainerResponse, Fault> {
        let unknown = || Fault::General(GeneralError::NotFound);
        let company = reader(admitted)?;
        let id = row(request.container_id.to_bytes());
        let after = i32::try_from(request.after.unwrap_or(0));
        let after = after.map_err(|_| Fault::invalid("after"))?;
        self.boundaries.step_boundary(Boundary::new(
            "movement.GetContainer",
            "read",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("movement.GetContainer"), |tx| {
            Box::pin(async move {
                let (owner, container) = container(tx, id).await?;
                if company.is_some_and(|company| company != owner) {
                    return Err(unknown());
                }
                let lines = tx.all::<ContainerLines>((id, after, LINES)).await?;
                let lines = lines.into_iter().map(line).collect::<Result<_, Fault>>()?;
                Ok(GetContainerResponse { container, lines })
            })
        })
        .await
    }
}

/// Which company may be read: that of the person, any for `business`.
fn reader<O: Declared>(admitted: &Admitted<O>) -> Result<Option<PartyId>, Fault> {
    let principal = admitted.principal();
    if principal.calling_module() == Some(Module::Business) {
        return Ok(None);
    }
    let whom = principal.acting_for();
    match (principal.caller(), whom) {
        (Caller::Business, Some(whom)) => Ok(Some(company(whom.whom())?)),
        _ => Err(Fault::General(GeneralError::FeatureDisabled)),
    }
}

/// The container with its company.
pub(crate) async fn container(
    tx: &mut Tx<'_>,
    id: RowId,
) -> Result<(PartyId, MovementContainer), Fault> {
    let damaged = || Fault::Damaged("container");
    let found = tx.optional::<ContainerOf>((id,)).await?;
    let (company, movement, _, state, count, currency, total) =
        found.ok_or(Fault::General(GeneralError::NotFound))?;
    let currency = Currency::parse(&currency).map_err(|_| damaged())?;
    let sums = tx.all::<ContainerSums>((id,)).await?;
    let items = sums
        .into_iter()
        .map(|(state, count, sum)| {
            Ok(MovementItemSum {
                state: MovementState::of(&state).ok_or_else(damaged)?,
                count: u32::try_from(count).map_err(|_| damaged())?,
                sum: Money::new(currency, sum),
            })
        })
        .collect::<Result<_, Fault>>()?;
    let container = MovementContainer {
        container_id: BulkFileId::from_bytes(*id.as_bytes()).map_err(|_| damaged())?,
        movement_id: MovementId::from_bytes(*movement.as_bytes()).map_err(|_| damaged())?,
        state: MovementState::of(&state).ok_or_else(damaged)?,
        count: u32::try_from(count).map_err(|_| damaged())?,
        total: Money::new(currency, total),
        items,
    };
    Ok((PartyId::parse(&company).map_err(|_| damaged())?, container))
}

fn line(
    (number, state, movement, reason): (i32, String, Option<RowId>, Option<String>),
) -> Result<MovementContainerItem, Fault> {
    let damaged = || Fault::Damaged("item");
    Ok(MovementContainerItem {
        number: u32::try_from(number).map_err(|_| damaged())?,
        state: MovementState::of(&state).ok_or_else(damaged)?,
        movement_id: movement
            .map(|id| MovementId::from_bytes(*id.as_bytes()).map_err(|_| damaged()))
            .transpose()?,
        reason: reason.as_deref().map(code).transpose()?,
    })
}

/// An item names the movement of its container, whose confirmation it rests on (MOV-080). The
/// container itself pays nobody: its two ends are the wallet that pays the items.
pub(crate) async fn show_items(
    tx: &mut Tx<'_>,
    ids: &[RowId],
    all: &mut [Stored],
) -> Result<(), Fault> {
    for one in all.iter_mut() {
        let movement = &mut one.movement;
        if movement.movement_type.as_str() == CONTAINER {
            movement.destination = movement.source.clone();
            movement.proof_class = MovementProofClass::Company;
        }
    }
    let of_company = |one: &Stored| {
        let module = one.movement.initiator.module.as_ref();
        module.is_some_and(|module| module.as_str() == MODULE)
    };
    if !all.iter().any(of_company) {
        return Ok(());
    }
    for (id, container, hash) in tx.all::<ItemsOf>((ids,)).await? {
        let id = id_of(id, MovementId::from_bytes)?;
        let Some(one) = all.iter_mut().find(|one| one.movement.movement_id == id) else {
            continue;
        };
        let movement = &mut one.movement;
        movement.parent_id = Some(id_of(container, MovementId::from_bytes)?);
        movement.relation = Some(MovementRelation::ItemOf);
        movement.proof_class = MovementProofClass::Company;
        movement.proof_hash = Some(hash_of(*hash.as_bytes())?);
    }
    Ok(())
}
