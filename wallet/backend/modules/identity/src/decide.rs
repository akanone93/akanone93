// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The decision of two members of staff about a recovery in review (`IDN-102`).

use kit_contract::{Admitted, Halt, Signed};
use kit_db::{Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use pin::PinApi;

use proofs::{Object, Value};

use crate::advance::hold;
use crate::module::{Fault, Outside, SignIn, row, unanswered};
use crate::queries::{AddReview, MoveRecovery, RecoveryConfirmers};
use crate::recovery::{NOT_POSSIBLE, Recovery};
use crate::risk::Verdict;
use crate::secrets::url64;
use crate::stops::Gives;
use crate::tell::tell;
use crate::{DecideRecoveryRequest, DecideRecoveryResponse, IdentityApprovalState};
use crate::{IdentityError, IdentityRecoveryState as State, IdentityReviewDecision, op};
use kit_contract::{Principal, StaffSigned};

/// The two members of staff who have signed a request.
pub(crate) fn two(signed: Option<&Signed>) -> Result<(RowId, RowId), Fault> {
    let both = signed.and_then(|signed| Some((signed.staff(), signed.second()?)));
    let (first, second) = both.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
    Ok((row(first.to_bytes()), row(second.to_bytes())))
}

/// The two signatures of this request as the PIN service takes them: the content that both
/// signed and, for each, the key, the nonce, the data of the authenticator and of the browser
/// and the signature. The request layer has checked the form; the PIN service checks both
/// against its own keys (W-0022, P1 8).
pub(crate) fn proof_of_two(who: &Principal) -> Result<Vec<u8>, Fault> {
    let missing = Fault::General(GeneralError::ApprovalRequired);
    let [first, second] = who.staff_signatures() else {
        return Err(missing);
    };
    if first.content != second.content {
        return Err(missing);
    }
    if first.credential == second.credential || first.signature == second.signature {
        return Err(IdentityError::SamePerson.into());
    }
    let signed = |one: &StaffSigned| {
        let parts = [
            &one.credential,
            &one.nonce.to_vec(),
            &one.authenticator_data,
            &one.client_data_json,
            &one.signature,
        ];
        let words: Option<Vec<String>> = parts.iter().map(|part| url64(part)).collect();
        words.map(|words| words.join(";"))
    };
    let both: Option<Vec<String>> = [first, second].into_iter().map(signed).collect();
    let mut object = Object::new();
    let content = url64(&first.content).ok_or_else(Fault::damaged)?;
    let content = object.put("content", Value::Text(content));
    content.map_err(|_| Fault::damaged())?;
    let both = Value::List(both.ok_or_else(Fault::damaged)?);
    object
        .put("signatures", both)
        .map_err(|_| Fault::damaged())?;
    Ok(object.write().into_bytes())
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
            let proof = proof_of_two(admitted.principal())?;
            let allowed = match request.decision {
                IdentityReviewDecision::Allow => true,
                IdentityReviewDecision::Refuse => false,
            };
            let item = request.approval_id;
            if let Some(held) = self.held_item(ctx, item).await? {
                let signed = (staff, &proof[..]);
                let state = self.decide_held(ctx, item, held, signed, allowed).await?;
                return Ok(DecideRecoveryResponse { state });
            }
            let found = self.recovery(ctx, item).await?;
            self.decided(ctx, &found, (staff, &proof), allowed).await?;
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
        ((first, second), proof): ((RowId, RowId), &[u8]),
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
        self.not_related((first, second), party).await?;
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
                tx.run::<AddReview>((key, first, second, allowed, proof))
                    .await?;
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

#[cfg(test)]
mod tests {
    use kit_contract::{Channel, Principal, StaffSigned};

    use super::proof_of_two;

    // Verifies: IDN-101, IDN-102.
    #[test]
    fn the_two_signatures_have_the_form_of_the_sample_in_the_proofs_document() {
        let document = include_str!("../../../../docs/contracts/proofs.md");
        let sample = document.lines().find(|l| l.starts_with(r#"{"content":"#));
        let signed = |first: u8| StaffSigned {
            content: b"sample".to_vec(),
            digest: [0; 32],
            nonce: [first.saturating_add(1); 32],
            credential: vec![first],
            authenticator_data: vec![first.saturating_add(2)],
            client_data_json: vec![first.saturating_add(3)],
            signature: vec![first.saturating_add(4)],
        };
        let cell = kit_ids::CellId::parse("cel_01m8qedc00e008000000000001");
        let both = cell.ok().map(|cell| {
            let who = Principal::public(cell, Channel::Ops);
            who.with_staff_signatures([signed(0x01), signed(0x11)])
        });
        let written = both.and_then(|who| proof_of_two(&who).ok());
        assert!(sample.is_some());
        assert_eq!(written.as_deref(), sample.map(str::as_bytes));
    }
}
