// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `movement.Cancel` (MOV-040, MOV-041): the initiator stops a movement that waits for a second
//! person or that is authorised and was not sent. The row of the movement decides between this
//! and every other step.

use kit_contract::{Admitted, Caller, EntityRef};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::MovementId;

use crate::engine::{Customer, Fault, row};
use crate::events_out::publish_ended;
use crate::process::step;
use crate::queries::LockMovement;
use crate::stored::{Stored, load};
use crate::{
    CancelRequest, CancelResponse, Engine, MovementError, MovementInitiatorKind, MovementState, op,
};

const LATE: MovementError = MovementError::NotCancellable {
    recall_offered: false,
};

impl Engine {
    /// Cancels a movement of this customer. A movement that is already `cancelled` is answered
    /// as it is.
    ///
    /// # Errors
    /// `NotFound` for what this person has not started, `NotCancellable` once it was sent or
    /// is final; a failure of the database, after which a repeat tells what stands. Staff and
    /// `trust` are refused.
    pub async fn cancel(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Cancel>,
        request: CancelRequest,
    ) -> Result<CancelResponse, Fault> {
        if admitted.principal().caller() == Caller::Business {
            return self.stop_container(ctx, admitted, &request).await;
        }
        if admitted.principal().caller() != Caller::Customer {
            return Err(Fault::General(GeneralError::FeatureDisabled));
        }
        let customer = Customer::of(admitted)?;
        if request.stop_id.is_some() {
            return Err(Fault::invalid("stop_id"));
        }
        let id = request.movement_id;
        let cause = Cause::operation("movement.Cancel");
        self.boundaries.step_boundary(Boundary::new(
            "movement.Cancel",
            "cancel",
            Moment::BeforeChange,
        ));
        let held = ctx
            .transaction_boxed(cause, |tx| Box::pin(self.withdraw(tx, &customer, id)))
            .await?;
        if let Some(stored) = held {
            if let Some(served) = &stored.service {
                // Only the module knows whether the service was given (MOV-107).
                self.ask_module(id, served, crate::Asked::Cancellation)
                    .await?;
                return Ok(CancelResponse {
                    movement: stored.movement,
                });
            }
            self.point()?;
            self.whole(ctx, id).await?;
            let given = if stored.claim.is_some() {
                let by = EntityRef::parse(&customer.party.to_string())
                    .map_err(|_| Fault::Damaged("party"))?;
                self.close_claim(ctx, &stored, Some(by)).await
            } else {
                self.give_back(ctx, &stored).await
            };
            // Whatever the call of the provider said, the row tells who has won.
            let now = self.movement(ctx, id).await?;
            match now.state {
                MovementState::Cancelled => {}
                MovementState::Authorised | MovementState::AwaitingApproval => {
                    let cause = given.err().unwrap_or(Fault::Unresolved);
                    return Err(Fault::Unsettled(id, Box::new(cause)));
                }
                _ => return Err(LATE.into()),
            }
        }
        let movement = self.movement(ctx, id).await?;
        Ok(CancelResponse { movement })
    }

    /// Ends what waits for a second person; answers what still has money reserved.
    async fn withdraw(
        &self,
        tx: &mut Tx<'_>,
        customer: &Customer,
        id: MovementId,
    ) -> Result<Option<Stored>, Fault> {
        tx.lock::<LockMovement>(&[row(id.to_bytes())]).await?;
        let own = |stored: &Stored| {
            stored.party == customer.party
                && stored.movement.initiator.kind == MovementInitiatorKind::Person
        };
        let stored = load(tx, id).await?.filter(own);
        let stored = stored.ok_or(Fault::General(GeneralError::NotFound))?;
        match stored.movement.state {
            MovementState::Cancelled => Ok(None),
            // The reserved money of a claim goes back with a journal.
            MovementState::AwaitingApproval if stored.claim.is_some() => Ok(Some(stored)),
            MovementState::AwaitingApproval => {
                let by = EntityRef::parse(&customer.party.to_string())
                    .map_err(|_| Fault::Damaged("party"))?;
                self.ended(tx, id, MovementState::Cancelled, Some(by))
                    .await?;
                Ok(None)
            }
            MovementState::Authorised if stored.movement.hold_id.is_some() => Ok(Some(stored)),
            _ => Err(LATE.into()),
        }
    }

    /// The first part of the release: `cancelled` and the counters free. False if the
    /// movement is not waiting for its sending any more.
    pub(crate) async fn withdrawn(&self, tx: &mut Tx<'_>, id: MovementId) -> Result<bool, Fault> {
        use MovementState::{Authorised, Cancelled};
        let states = tx.lock::<LockMovement>(&[row(id.to_bytes())]).await?;
        let state = states.into_iter().find_map(|(state,)| state);
        if state.as_deref() != Some(Authorised.code()) {
            return Ok(false);
        }
        self.point()?;
        step(tx, id, (Authorised, Cancelled), None, self.now()).await?;
        self.point()?;
        self.parts.pricing.release_limits(tx, id).await?;
        self.point()?;
        Ok(true)
    }

    /// The last part of the release: the event.
    pub(crate) async fn cancelled(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        by: EntityRef,
    ) -> Result<(), Fault> {
        let done = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        publish_ended(tx, &done, Some(by)).await?;
        self.point()
    }
}
