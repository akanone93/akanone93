// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `movement.GetState`: how a movement stands, told to the module that asked for its quote and
//! to no other (MOV-096), and `movement.GetMandate` for the owner of a mandate. It is read from the primary database.

use kit_contract::Admitted;
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::MovementId;

use crate::engine::{Fault, row};
use crate::mandate::held;
use crate::queries::{Asked, Close, FindKey, QuoteOf};
use crate::stored::load;
use crate::submit::key_of;
use crate::{
    Engine, GetMandateRequest, GetMandateResponse, GetStateRequest, GetStateResponse,
    MovementError, MovementLookup, MovementStanding, op,
};

fn unknown() -> Fault {
    Fault::General(GeneralError::NotFound)
}

async fn standing(tx: &mut Tx<'_>, id: RowId) -> Result<GetStateResponse, Fault> {
    let id = MovementId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("movement"))?;
    let movement = load(tx, id).await?.ok_or_else(unknown)?.movement;
    Ok(GetStateResponse {
        standing: Some(MovementStanding {
            movement_id: movement.movement_id,
            state: movement.state,
            outcome: movement.outcome,
            reason: movement.reason,
        }),
        may_follow: false,
    })
}

impl Engine {
    /// State, outcome and reason of a movement by its ID, its quote or its key.
    ///
    /// # Errors
    /// `NotFound` for what the calling module has not asked for, and a failure of the
    /// database.
    pub async fn get_state(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetState>,
        request: GetStateRequest,
    ) -> Result<GetStateResponse, Fault> {
        let module = admitted.principal().calling_module();
        let module = module.ok_or(MovementError::TypeNotAvailable)?.name();
        let asked = &request;
        let boundary = Boundary::new("movement.GetState", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("movement.GetState"), |tx| {
            Box::pin(self.state_in(tx, module, &asked.lookup))
        })
        .await
    }

    /// How a mandate stands, for the module that owns it.
    ///
    /// # Errors
    /// `NotFound` for an unknown mandate and for that of another module, and a failure of the
    /// database.
    pub async fn get_mandate(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetMandate>,
        request: GetMandateRequest,
    ) -> Result<GetMandateResponse, Fault> {
        let module = admitted.principal().calling_module();
        let module = module.ok_or(MovementError::TypeNotAvailable)?.name();
        let id = request.mandate_id;
        let boundary = Boundary::new("movement.GetMandate", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation("movement.GetMandate"), |tx| {
            Box::pin(async move {
                let found = held(tx, id).await?;
                let found = found.filter(|mandate| mandate.owner == module);
                let mandate = found.ok_or_else(unknown)?.answer(id)?;
                Ok(GetMandateResponse { mandate })
            })
        })
        .await
    }

    async fn state_in(
        &self,
        tx: &mut Tx<'_>,
        module: &str,
        lookup: &MovementLookup,
    ) -> Result<GetStateResponse, Fault> {
        let quote = match lookup {
            MovementLookup::QuoteId(quote) => row(quote.to_bytes()),
            MovementLookup::MovementId(id) => {
                let found = tx.optional::<QuoteOf>((row(id.to_bytes()),)).await?;
                found.ok_or_else(unknown)?.0
            }
            MovementLookup::Key(key) => {
                let principal = format!("module:{module}");
                let key = key_of(Some(key))?;
                return match tx.optional::<FindKey>((&principal, key)).await? {
                    Some((id,)) => standing(tx, id).await,
                    // The quote of an unused key is not known, so one may still follow.
                    None => Ok(GetStateResponse {
                        standing: None,
                        may_follow: true,
                    }),
                };
            }
        };
        let found = tx.optional::<Asked>((quote,)).await?;
        let found = found.filter(|(owner, ..)| owner == module);
        let (_, until, movement) = found.ok_or_else(unknown)?;
        if let Some(id) = movement {
            return standing(tx, id).await;
        }
        let now = self.now();
        if now < until {
            return Ok(GetStateResponse {
                standing: None,
                may_follow: true,
            });
        }
        let closed = tx.optional::<Close>((quote, now)).await?;
        if matches!(closed, Some((true,))) {
            return Ok(GetStateResponse {
                standing: None,
                may_follow: false,
            });
        }
        // A submission came in between; read what it has stored.
        let found = tx.optional::<Asked>((quote,)).await?;
        let id = found.and_then(|(_, _, movement)| movement);
        standing(tx, id.ok_or_else(unknown)?).await
    }
}
