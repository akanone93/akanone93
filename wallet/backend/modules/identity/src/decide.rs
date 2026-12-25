// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The decision of two members of staff about a recovery in review (`IDN-102`).

use kit_contract::{Admitted, Halt, Signed};
use kit_db::{Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use pin::PinApi;

use crate::advance::hold;
use crate::module::{Fault, Outside, SignIn, row, unanswered};
use crate::queries::{AddReview, MoveRecovery, RecoveryConfirmers};
use crate::recovery::{NOT_POSSIBLE, Recovery};
use crate::risk::Verdict;
use crate::stops::Gives;
use crate::tell::tell;
use crate::{DecideRecoveryRequest, DecideRecoveryResponse, IdentityApprovalState};
use crate::{IdentityError, IdentityRecoveryState as State, IdentityReviewDecision, op};

/// The two members of staff who have signed a request.
pub(crate) fn two(signed: Option<&Signed>) -> Result<(RowId, RowId), Fault> {
    let both = signed.and_then(|signed| Some((signed.staff(), signed.second()?)));
    let (first, second) = both.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
    Ok((row(first.to_bytes()), row(second.to_bytes())))
}

impl<P: PinApi<Store = kit_contract::NoStore>, O: Outside> SignIn<P, O> {
    /// `identity.DecideRecovery`. Who started or confirmed the recovery decides nothing.
    ///
    /// # Errors
    /// `WLT-1423` for the same person, `WLT-1421` for a recovery that is not in review.
    pub async fn decide_recovery(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecideRecovery>,
        request: DecideRecoveryRequest,
    ) -> Result<DecideRecoveryResponse, Halt<IdentityError>> {
        let done = async {
            let staff = two(admitted.principal().evidence().signed())?;
            let found = self.recovery(ctx, request.approval_id).await?;
            let allowed = match request.decision {
                IdentityReviewDecision::Allow => true,
                IdentityReviewDecision::Refuse => false,
            };
            self.decided(ctx, &found, staff, allowed).await?;
            let state = if allowed {
                IdentityApprovalState::Granted
            } else {
                IdentityApprovalState::Refused
            };
            Ok::<_, Fault>(DecideRecoveryResponse { state })
        };
        done.await.map_err(|fault| Halt::from(fault.refusal()))
    }

    async fn decided(
        &self,
        ctx: &mut Context,
        found: &Recovery,
        (first, second): (RowId, RowId),
        allowed: bool,
    ) -> Result<(), Fault> {
        let party = found.party.filter(|_| found.open());
        let party = party.ok_or(NOT_POSSIBLE)?;
        if found.state != State::Review {
            return Err(NOT_POSSIBLE);
        }
        let key = found.row();
        let confirmers = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let rows = rx.all::<RecoveryConfirmers>((key,)).await;
                    rows.map_err(Fault::from)
                })
            })
            .await?;
        let took_part = |staff: RowId| {
            found.started_by == Some(staff)
                || confirmers
                    .iter()
                    .any(|(confirmer, other)| *confirmer == staff || *other == Some(staff))
        };
        if took_part(first) || took_part(second) {
            return Err(IdentityError::SamePerson.into());
        }
        if allowed {
            self.may_give(ctx, (Some(party), None), Gives::NewMeans)
                .await?;
            // Two members of staff meet a challenge and a hold; silence decides nothing.
            let judged = self.recovery_judged(ctx, found, party).await?;
            if judged.verdict == Verdict::Refuse {
                self.refuse(ctx, found, "risk").await?;
                return Err(IdentityError::RefusedByCheck.into());
            }
            if !judged.answered {
                return Err(unanswered());
            }
        }
        let person = row(party.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "identity.decide",
            "decided 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("identity.DecideRecovery"), |tx| {
            Box::pin(async move {
                hold(tx, person, key).await?;
                tx.run::<AddReview>((key, first, second, allowed)).await?;
                let next = if allowed {
                    ("ready", None)
                } else {
                    ("refused", Some("review"))
                };
                tx.run::<MoveRecovery>((key, next.0, next.1)).await?;
                tell(tx).await
            })
        })
        .await
    }
}
