// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Acting for an outlet, shop, company or child: a person acts only with the own sign-in, and
//! only as long as `party` says that the right holds (`IDN-060..062`).

use core::time::Duration;
use kit_flow::{Boundary, Moment};

use kit_contract::{Admitted, EntityRef, Halt};
use kit_db::{At, Cause, Context};
use kit_errors::GeneralError;
use kit_ids::{PartyId, SessionId};

use crate::module::{Fault, Outside, SignIn, row, unanswered};
use crate::queries::ViewSession;
use crate::queries::{AddSignal, AddSwitched, EndActing, EndSessions, FindAccess, RaisingNow};
use crate::session::{Asking, Need, own, view};
use crate::tell::tell;
use crate::{IdentityError, IdentityRole, SwitchRoleRequest, SwitchRoleResponse, op};

impl<P: Send + Sync, O: Outside> SignIn<P, O> {
    /// While access is not open, a trusted phone signs in and reads and does nothing else
    /// (`IDN-056`).
    pub(crate) async fn open_access(&self, ctx: &mut Context, party: PartyId) -> Result<(), Fault> {
        let person = row(party.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    rx.optional::<FindAccess>((person,))
                        .await
                        .map_err(Fault::from)
                })
            })
            .await?;
        match found {
            Some((state, ..)) if state == "open" => Ok(()),
            _ => Err(IdentityError::AccessBlocked.into()),
        }
    }

    /// `WLT-1395` with the end of the cooling-off while it runs (`IDN-075`).
    pub(crate) async fn not_cooling(&self, ctx: &mut Context, party: PartyId) -> Result<(), Fault> {
        let person = row(party.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    rx.optional::<RaisingNow>((person,))
                        .await
                        .map_err(Fault::from)
                })
            })
            .await?;
        match found {
            Some((false, _)) => Ok(()),
            Some((true, Some(At(until)))) => {
                let left = until
                    .unix_millis()
                    .saturating_sub(self.clock.now().unix_millis());
                let after = Duration::from_millis(u64::try_from(left).unwrap_or(0));
                Err(IdentityError::CoolingOff { after }.into())
            }
            _ => Err(Fault::damaged()),
        }
    }

    /// `identity.SwitchRole`: a new session on the evidence of the same sign-in; the one before
    /// ends.
    ///
    /// # Errors
    /// `WLT-0005` for a right that `party` does not confirm, `WLT-1430` while access is not
    /// open, and those of the own session.
    pub async fn switch_role(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::SwitchRole>,
        request: SwitchRoleRequest,
    ) -> Result<SwitchRoleResponse, Halt<IdentityError>> {
        let asking = Asking::of(admitted.principal()).map_err(|f| Halt::from(f.refusal()))?;
        let done = self.switch(ctx, &asking, &request).await;
        done.map_err(|fault| fault.halt(asking.session))
    }

    async fn right_holds(
        &self,
        party: PartyId,
        role: IdentityRole,
        acting_for: Option<&EntityRef>,
    ) -> Result<bool, Fault> {
        let Some(whom) = acting_for else {
            return Ok(true);
        };
        let answer = self.outside.check_right(party, role, whom).await;
        answer.ok_or_else(unanswered)
    }

    async fn switch(
        &self,
        ctx: &mut Context,
        asking: &Asking,
        request: &SwitchRoleRequest,
    ) -> Result<SwitchRoleResponse, Fault> {
        let operation = "identity.SwitchRole";
        let (role, whom) = (request.role, request.acting_for.as_ref());
        let needs_one = !matches!(role, IdentityRole::Customer);
        if matches!(role, IdentityRole::Partner) || (needs_one && whom.is_none()) {
            return Err(Fault::invalid("role"));
        }
        self.standing(ctx, asking, (Need::Use, operation)).await?;
        self.open_access(ctx, asking.party).await?;
        if !self.right_holds(asking.party, role, whom).await? {
            return Err(GeneralError::NotAllowed.into());
        }
        let new = SessionId::new(&*self.clock, &*self.random);
        self.follow(ctx, asking, new, (role, whom)).await?;
        let after = asking.moved_to(new);
        // The right may have ended meanwhile, before its event could see this session.
        if !self.right_holds(asking.party, role, whom).await? {
            self.end_session_of(ctx, new, "relation_ended").await?;
            return Err(GeneralError::NotAllowed.into());
        }
        let token = self.next_token(ctx, &after).await?;
        let id = row(new.to_bytes());
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(
                    async move { rx.optional::<ViewSession>((id,)).await.map_err(Fault::from) },
                )
            })
            .await?;
        let found = found.ok_or_else(Fault::damaged)?;
        let session = view(found, asking.party, Some(new))?;
        Ok(SwitchRoleResponse { session, token })
    }

    /// Ends the session of the request and opens the next one, or neither.
    async fn follow(
        &self,
        ctx: &mut Context,
        asking: &Asking,
        new: SessionId,
        (role, whom): (IdentityRole, Option<&EntityRef>),
    ) -> Result<(), Fault> {
        let idle = self.idle();
        let (old, new) = (row(asking.session.to_bytes()), row(new.to_bytes()));
        let person = row(asking.party.to_bytes());
        let whom = whom.map(|whom| whom.as_str().to_owned());
        self.boundaries.step_boundary(Boundary::new(
            "identity.roles",
            "follow 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.SwitchRole"), |tx| {
            let whom = whom.as_deref();
            Box::pin(async move {
                if let Err(error) = own(tx, asking, (Need::Use, idle, &[])).await? {
                    return Ok::<_, Fault>(Err(error));
                }
                tx.run::<EndSessions>((&[old], "role_switched")).await?;
                let values = (new, old, role.code(), whom);
                let added = tx.optional::<AddSwitched>(values).await?;
                added.ok_or_else(Fault::damaged)?;
                tx.run::<AddSignal>(("role_changed", person, Some(new), None, None))
                    .await?;
                tell(tx).await?;
                Ok(Ok(()))
            })
        })
        .await??;
        Ok(())
    }

    async fn end_session_of(
        &self,
        ctx: &mut Context,
        session: SessionId,
        reason: &'static str,
    ) -> Result<(), Fault> {
        let id = row(session.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "identity.roles",
            "end_session_of 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.EndSession"), |tx| {
            Box::pin(async move {
                tx.run::<EndSessions>((&[id], reason)).await?;
                tell(tx).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// For `party.relationEnded` (`person` set) and a `party.statusChanged` that ends a right
    /// (`person` empty): the sessions that act for `whom` end at once (`IDN-062`). A repeat
    /// changes nothing. How many ended.
    ///
    /// # Errors
    /// Every fault of the database, so that the event comes again.
    pub async fn right_ended(
        &self,
        ctx: &mut Context,
        person: Option<PartyId>,
        whom: &EntityRef,
    ) -> Result<u64, Halt<IdentityError>> {
        let person = person.map(|party| row(party.to_bytes()));
        let reason = if person.is_some() {
            "relation_ended"
        } else {
            "party_status"
        };
        let whom = whom.as_str();
        self.boundaries.step_boundary(Boundary::new(
            "identity.roles",
            "right_ended 1",
            Moment::BeforeChange,
        ));
        let done = ctx
            .transaction_boxed(Cause::operation("identity.EndSession"), |tx| {
                Box::pin(async move {
                    let ended = tx.run::<EndActing>((whom, person, reason)).await?;
                    tell(tx).await?;
                    Ok::<_, Fault>(ended)
                })
            })
            .await;
        done.map_err(|fault| Halt::from(fault.refusal()))
    }
}
