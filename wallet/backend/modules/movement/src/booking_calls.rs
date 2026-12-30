// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The calls of the provider of balances that the engine makes for a movement, and the hold
//! that lives as long as the movement is open.

use kit_contract::{Admitted, Approved, Call, Declared, KeptApproval, Module, Principal, UuidText};
use kit_db::Cause;
use kit_flow::{Boundary, Moment};
use kit_ids::Instant;
use wallets::provider::PostRequest;

use crate::booking::{CALL_MS, PROLONG, key_of_step};
use crate::definitions::Definition;
use crate::engine::{CLAIM, Fault, row};
use crate::journal::{approvers, definition_of, invalid, lines};
use crate::queries::LockMovement;
use crate::sending::JOB;
use crate::stored::Stored;
use crate::submit::bytes;
use crate::{Engine, MovementState};
use kit_db::Context;

impl Engine {
    /// Moves the end of the hold of an open movement past now, in steps of `step` from its
    /// deadline, so that the same moment is asked once (`MOV-029`).
    pub(crate) async fn prolong(
        &self,
        ctx: &mut Context,
        stored: &Stored,
        deadline_ms: i64,
        step: Option<i64>,
    ) -> Result<(), Fault> {
        let (Some(step), Some(hold)) = (step.filter(|step| *step > 0), stored.movement.hold_id)
        else {
            return Ok(());
        };
        let passed = self.now().saturating_sub(deadline_ms).max(0);
        let steps = passed.checked_div(step).unwrap_or(0).saturating_add(1);
        let until = deadline_ms.saturating_add(steps.saturating_mul(step));
        let until = Instant::from_unix_millis(until).map_err(|_| Fault::Damaged("instant"))?;
        let admitted = self.call_of(stored, None, Vec::new(), PROLONG)?;
        let id = stored.movement.movement_id;
        let (admitted, provider) = (&admitted, &self.parts.provider);
        self.boundaries
            .step_boundary(Boundary::new(JOB, "prolong", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::job(JOB), |tx| {
            Box::pin(async move {
                let states = tx.lock::<LockMovement>(&[row(id.to_bytes())]).await?;
                let open = states.iter().any(|(state,)| {
                    let state = state.as_deref().and_then(MovementState::of);
                    matches!(
                        state,
                        Some(
                            MovementState::Authorised
                                | MovementState::Dispatched
                                | MovementState::Pending
                        )
                    )
                });
                if open {
                    provider.prolong_hold(tx, admitted, hold, until).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// The same content at every call for a movement, as its key asks for.
    pub(crate) fn post_request(
        &self,
        stored: &Stored,
        kept: &[KeptApproval],
    ) -> Result<PostRequest, Fault> {
        let movement = &stored.movement;
        let known = definition_of(stored)?;
        // A claim is reserved with a journal of its own.
        let definition = &if movement.movement_type.as_str() == CLAIM {
            Definition {
                postings: known.reserve,
                ..*known
            }
        } else {
            *known
        };
        // The provider books under the first version of the rule of a type.
        if definition.version != 1 {
            return Err(invalid());
        }
        let created =
            Instant::from_unix_millis(stored.created_ms).map_err(|_| Fault::Damaged("instant"))?;
        let value_date = self
            .parts
            .zone
            .business_date(created, self.parts.closing)
            .map_err(|_| Fault::Damaged("instant"))?;
        Ok(PostRequest {
            movement_id: movement.movement_id,
            r#type: movement.movement_type.clone(),
            lines: lines(definition, stored, None)?,
            value_date,
            approved_by: approvers(stored, kept)?,
        })
    }

    /// The call of `wallet.Post` by this module. Where all holders had to confirm, it hands on
    /// the confirmations that the movement keeps, also when the job carries it out; else the
    /// payer's own approval, only if the call of the movement carries it for exactly the
    /// approved content.
    pub(crate) fn call_of<O: Declared>(
        &self,
        stored: &Stored,
        approved: Option<&Approved>,
        kept: Vec<KeptApproval>,
        step: u8,
    ) -> Result<Admitted<O>, Fault> {
        let key = key_of_step(stored.movement.movement_id, step)?;
        self.call_keyed(stored, approved, kept, key)
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "the engine hands on the confirmations that it keeps with this movement"
    )]
    pub(crate) fn call_keyed<O: Declared>(
        &self,
        stored: &Stored,
        approved: Option<&Approved>,
        kept: Vec<KeptApproval>,
        key: UuidText,
    ) -> Result<Admitted<O>, Fault> {
        let principal = Principal::module(self.parts.cell, Module::Movement, "movement.Submit")
            .ok_or(Fault::Damaged("purpose"))?;
        let own =
            approved.filter(|seen| bytes(seen.content().as_str()) == Some(stored.approval_hash));
        let principal = match own {
            _ if !kept.is_empty() => principal
                .with_kept(kept)
                .ok_or(Fault::Damaged("approval"))?,
            Some(seen) => principal.handing_on(stored.party, seen.clone()),
            None => principal,
        };
        let deadline = Instant::from_unix_millis(self.now().saturating_add(CALL_MS))
            .map_err(|_| Fault::Damaged("instant"))?;
        Admitted::check(&Call::new(principal, deadline).with_key(key)).map_err(Fault::General)
    }
}
