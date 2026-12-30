// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The end of the payout account (W-0021, `GRD-014`): the right of the owner is checked here,
//! `settlement` checks the pass itself. No PIN and no second person.

use kit_contract::Admitted;
use kit_db::Context;
use kit_flow::{Boundary, Moment};

use crate::change::change;
use crate::core::person;
use crate::fault::{Fault, NOT_FOUND};
use crate::once::Once;
use crate::queries::EndPayoutRef;
use crate::{AgentModule, EndPayoutAccountRequest, EndPayoutAccountResponse, Outside, op};

impl<O: Outside> AgentModule<O> {
    pub(crate) async fn end_payout(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::EndPayoutAccount>,
        request: EndPayoutAccountRequest,
    ) -> Result<EndPayoutAccountResponse, Fault> {
        let principal = admitted.principal();
        let owner = person(principal)?;
        // Somebody who acts for another is not the owner.
        if principal.acting_for().is_some() {
            return Err(NOT_FOUND);
        }
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.known(ctx).await? {
            return Ok(first);
        }
        let agent = self.agent(ctx, owner).await?.ok_or(NOT_FOUND)?;
        self.boundaries.step_boundary(Boundary::new(
            "agent.EndPayoutAccount",
            "settlement",
            Moment::BeforeSending,
        ));
        // `settlement` gives the same answer to the same end again.
        let ended = self
            .outside
            .end_payout_account(principal, request.destination_id.as_str())
            .await?;
        let ended_at = ended.ok_or(NOT_FOUND)?;
        let row = agent.row;
        change!(self, ctx, once, "agent.EndPayoutAccount", tx => {
            tx.run::<EndPayoutRef>((row,)).await?;
            EndPayoutAccountResponse { ended_at }
        })
    }
}
