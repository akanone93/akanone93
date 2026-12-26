// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `identity` says about the onboarding of an applicant.

use kit_db::Context;
use kit_flow::{Boundary, Moment};
use kit_ids::ApplicationId;

use crate::core::changed_state;
use crate::fault::Fault;
use crate::queries::{AgentByApplication, CloseOutlets, SetState};
use crate::{AgentModule, Outside};

impl<O: Outside> AgentModule<O> {
    /// What `onboarding` tells about an application: `completed` starts the checks, every
    /// other end stops the record (AGT-001). The same news again changes nothing.
    ///
    /// # Errors
    /// Where the database does not answer.
    pub async fn onboarding_ended(
        &self,
        ctx: &mut Context,
        application: ApplicationId,
        completed: bool,
    ) -> crate::Answer<()> {
        let application = application.to_string();
        self.boundaries.step_boundary(Boundary::new(
            "agent.OnboardingEnded",
            "store",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(kit_db::Cause::operation("agent.OnboardingEnded"), |tx| {
            let application = &application;
            Box::pin(async move {
                let found = tx.optional::<AgentByApplication>((application,)).await?;
                let Some((row, party, state)) = found else {
                    return Ok::<_, Fault>(());
                };
                let (new, reason) = match (completed, state.as_str()) {
                    (true, "applied") => ("checking", "identified"),
                    (false, "applied" | "checking") => ("terminated", "identification_failed"),
                    _ => return Ok(()),
                };
                if tx
                    .optional::<SetState>((row, &state, new, Some(reason)))
                    .await?
                    .is_some()
                {
                    if !completed {
                        tx.run::<CloseOutlets>((row,)).await?;
                    }
                    changed_state(tx, &party, &state, new, reason).await?;
                }
                Ok(())
            })
        })
        .await
        .map_err(|_| crate::Unanswered)
    }
}
