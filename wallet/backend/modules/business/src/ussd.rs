// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Deciding a waiting payment on USSD (BUS-122). The gateway writes the page and `identity`
//! checks the PIN; this module stores a vote only when `identity` says that the PIN of this
//! approval was verified in a session of this person that still lives.

use kit_contract::{Admitted, Approval};
use kit_flow::{Boundary, Moment};

use crate::access::Acting;
use crate::{BusinessModule, DecideApprovalRequest, Fault, op};

impl BusinessModule {
    /// Refuses unless the PIN proof of this approval holds (IDN-111). Nothing is stored here,
    /// so a session that ends before the PIN leaves no vote.
    pub(crate) async fn pin_of_session(
        &self,
        admitted: &Admitted<op::DecideApproval>,
        who: Acting,
        request: &DecideApprovalRequest,
    ) -> Result<(), Fault> {
        admitted
            .demand(&[Approval::Approve])
            .map_err(Fault::General)?;
        let missing = || Fault::General(kit_errors::GeneralError::ApprovalRequired);
        let approval = admitted.evidence().approval().ok_or_else(missing)?.id();
        self.boundaries.step_boundary(Boundary::new(
            "business.DecideApproval",
            "record_vote",
            Moment::BeforeSending,
        ));
        let proof = self
            .others
            .ussd_proof(who.person, approval, request.content_hash.as_str());
        proof.await?;
        Ok(())
    }
}
