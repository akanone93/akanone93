// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `onboarding.ApproveDataReview` (W-0022, P2 16): two members of staff with a reason approve
//! the review of the data of a customer, neither of them for the own data or that of a
//! relative.

use kit_contract::Admitted;
use kit_db::Context;
use kit_errors::GeneralError;

use crate::fault::Fault;
use crate::module::OnboardingModule;
use crate::once::Once;
use crate::ports::Ports;
use crate::{ApproveDataReviewRequest, ApproveDataReviewResponse, OnboardingError, op};

/// Who approves, why, and under which key.
pub(crate) struct Approving {
    pub(crate) first: String,
    pub(crate) second: String,
    pub(crate) reason: String,
    pub(crate) once: Once,
}

impl<P: Ports> OnboardingModule<P> {
    pub(crate) async fn data_review_approved(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ApproveDataReview>,
        request: ApproveDataReviewRequest,
    ) -> Result<ApproveDataReviewResponse, Fault> {
        // Who only signs as the second person does not approve.
        if !admitted.holds("wallet.onboarding.approve_review") {
            return Err(GeneralError::NotAllowed.into());
        }
        let signed = admitted.evidence().signed();
        let signed = signed.ok_or(GeneralError::NotAllowed)?;
        let second = signed.second().ok_or(GeneralError::ApprovalRequired)?;
        let first = signed.staff();
        if first == second {
            return Err(OnboardingError::DecisionNotAllowed.into());
        }
        let once = self.once(admitted, &request)?;
        if let Some(answer) = self.first_of(ctx, &once).await? {
            return Ok(answer);
        }
        let party = request.party_id;
        for staff in [first, second] {
            if self.ports.related(staff, party).await != Some(false) {
                return Err(OnboardingError::DecisionNotAllowed.into());
            }
        }
        let approving = Approving {
            first: first.to_string(),
            second: second.to_string(),
            reason: request.reason_code.as_str().to_owned(),
            once,
        };
        self.approve_review(ctx, party, approving).await
    }
}
