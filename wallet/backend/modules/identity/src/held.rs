// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A step that `risk` holds and that is no recovery: staff find it as a job of the queue
//! `recovery_review` (identity.md §14). Nothing is trusted by it. Two members of staff release
//! or refuse it (W-0022, P1 10); a release lifts the hold of the same step of the same person
//! once, and the person confirms anew.

use kit_db::{Cause, Context, Reason, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, PartyId, StaffId};
use kit_jobs::Plan;
use pin::PinApi;

use crate::module::{Fault, Outside, SignIn, row};
use crate::queries::{AddHeld, DecideHeld, EndReview, FindHeld, HeldRefused, UseRelease};
use crate::recovery::NOT_POSSIBLE;
use crate::stops::Gives;
use crate::{IdentityApprovalState, IdentityError, Storage};

const HELD: Plan = Plan::new("identity.RecoveryReview");

/// What holds for a step that `risk` holds now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Held {
    /// Staff have released it, and this use is the only one.
    Released,
    /// It waits for staff.
    Waiting,
}

/// The step that is held.
#[derive(Clone, Copy)]
pub(crate) struct Step<'a> {
    pub(crate) party: PartyId,
    /// `phone` or `change`.
    pub(crate) kind: &'static str,
    /// What makes the step the same one when it is tried again.
    pub(crate) parts: &'a [&'a [u8]],
}

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// Uses a release of this step, or puts it into the queue under `item`, once.
    ///
    /// # Errors
    /// `WLT-1351` while a refusal of staff holds.
    pub(crate) async fn held(
        &self,
        ctx: &mut Context,
        step: Step<'_>,
        item: ApprovalId,
    ) -> Result<Held, Fault> {
        let owner = step.party.to_bytes();
        let mut named = vec![step.kind.as_bytes(), &owner];
        named.extend_from_slice(step.parts);
        let subject = self.secrets.hash("held", &named);
        let (person, kind) = (row(owner), step.kind);
        let seconds = i32::try_from(self.settings.request_seconds).map_err(|_| Fault::damaged())?;
        let id = row(item.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "identity.held",
            "held 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.HoldStep"), |tx| {
            Box::pin(async move {
                let values = (person, kind, &subject[..]);
                if tx.optional::<UseRelease>(values).await?.is_some() {
                    return Ok(Held::Released);
                }
                let values = (person, kind, &subject[..]);
                if tx.optional::<HeldRefused>(values).await?.is_some() {
                    return Err(IdentityError::RefusedByCheck.into());
                }
                let values = (id, person, kind, &subject[..], seconds);
                if tx.optional::<AddHeld>(values).await?.is_some() {
                    let reason = Reason::new("risk_hold");
                    let key = item.to_bytes();
                    kit_jobs::report(tx, Storage, &HELD, item, &key, reason).await?;
                }
                Ok::<_, Fault>(Held::Waiting)
            })
        })
        .await
    }

    /// The person and whether it still waits, if this item is a held step and no recovery.
    pub(crate) async fn held_item(
        &self,
        ctx: &mut Context,
        item: ApprovalId,
    ) -> Result<Option<(RowId, bool)>, Fault> {
        let id = row(item.to_bytes());
        ctx.read_boxed(|rx| {
            Box::pin(async move { rx.optional::<FindHeld>((id,)).await.map_err(Fault::from) })
        })
        .await
    }

    /// `identity.DecideRecovery` for a held step: not the person and no relative of hers.
    pub(crate) async fn decide_held(
        &self,
        ctx: &mut Context,
        item: ApprovalId,
        (person, open): (RowId, bool),
        (staff, proof): ((RowId, RowId), &[u8]),
        allowed: bool,
    ) -> Result<IdentityApprovalState, Fault>
    where
        P: PinApi<Store = kit_contract::NoStore>,
    {
        let party = PartyId::from_bytes(*person.as_bytes()).map_err(|_| Fault::damaged())?;
        self.not_related(staff, party).await?;
        if !open {
            return Err(NOT_POSSIBLE);
        }
        if allowed {
            self.may_give(ctx, (Some(party), None), Gives::NewMeans)
                .await?;
        }
        let seconds = i32::try_from(self.settings.request_seconds).map_err(|_| Fault::damaged())?;
        let id = row(item.to_bytes());
        let (first, second) = staff;
        self.boundaries.step_boundary(Boundary::new(
            "identity.held",
            "decide_held 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.DecideRecovery"), |tx| {
            Box::pin(async move {
                let values = (id, first, second, allowed, proof, seconds);
                let decided = tx.optional::<DecideHeld>(values).await?;
                decided.ok_or(NOT_POSSIBLE)?;
                let state = if allowed { "cancelled" } else { "refused" };
                tx.run::<EndReview>((id, state)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(if allowed {
            IdentityApprovalState::Granted
        } else {
            IdentityApprovalState::Refused
        })
    }

    /// Neither member of staff is this person or a relative of hers; not knowing is no.
    pub(crate) async fn not_related(
        &self,
        (first, second): (RowId, RowId),
        party: PartyId,
    ) -> Result<(), Fault> {
        for staff in [first, second] {
            let staff = StaffId::from_bytes(*staff.as_bytes()).map_err(|_| Fault::damaged())?;
            if self.outside.related_to(staff, party).await != Some(false) {
                return Err(IdentityError::SamePerson.into());
            }
        }
        Ok(())
    }
}
