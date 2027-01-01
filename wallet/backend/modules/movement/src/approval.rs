// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The confirmations that do not come with `movement.Submit`: a sealed PIN
//! (`movement.ApproveWithPin`) and the decision of a second person (`movement.DecideApproval`,
//! MOV-052). In both the engine writes the content itself and compares it with what was
//! confirmed. An approval ends at the `until` of that content.

use kit_contract::{Admitted, Approval, EntityRef};
use kit_db::{Cause, Context, Digest, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{ApprovalId, Instant, MovementId, PartyId, QuoteId};
use kit_money::Money;

use crate::content::{Payment, canonical, object};
use crate::engine::{Customer, Fault, Receiver, row};
use crate::events_out::publish_ended;
use crate::exchange::act;
use crate::ports::{SealedPin, WalletFacts};
use crate::process::step;
use crate::queries::{Decide, FindKey, FindQuote, HashOf, LockMovement, Overdue};
use crate::stored::{Stored, load};
use crate::submit::{bytes, key_of, proof};
use crate::{
    ApproveWithPinRequest, ApproveWithPinResponse, DecideApprovalRequest, DecideApprovalResponse,
    Engine, Movement, MovementDecision, MovementError, MovementEvidenceMethod, MovementShown,
    MovementState, MovementWaiting, SubmitRequest, op,
};

/// The object of what was shown, in the canonical form of `proofs.md` §2.2, the bytes that the
/// phone has signed: `lines` stands in base64url there. No value needs an escape.
fn shown(shown: &MovementShown) -> Result<String, MovementError> {
    let lines = bytes(shown.lines.as_str()).ok_or(MovementError::ApprovalInvalid)?;
    Ok(format!(
        "{{\"language\":\"{}\",\"lines\":\"{}\",\"release\":\"{}\"}}",
        shown.language.as_str(),
        proofs::Word::write(&proofs::Hash::from(lines)),
        shown.release.as_str()
    ))
}

/// What one decision of a second person asks.
struct Decision {
    movement: MovementId,
    me: PartyId,
    device: String,
    session: RowId,
    phone_key: String,
    /// The approval of the call; nothing for a decline.
    approval: Option<(ApprovalId, [u8; 32], String)>,
}

impl Engine {
    /// `movement.Submit` with a sealed PIN instead of finished evidence. Nothing is stored,
    /// and the quote stays open, until the PIN service has said that the PIN is right.
    ///
    /// # Errors
    /// Those of `submit`, `ApprovalInvalid` for content that the engine does not write itself,
    /// and the refusal of the PIN service.
    pub async fn approve_with_pin(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ApproveWithPin>,
        request: ApproveWithPinRequest,
    ) -> Result<ApproveWithPinResponse, Fault> {
        let customer = Customer::of(admitted)?;
        let approved = proof(admitted)?;
        let evidence = &request.evidence;
        // The page of USSD is not built, and the engine takes no PIN proof from the caller.
        if request.input_statement.is_some() {
            return Err(Fault::invalid("input_statement"));
        }
        if evidence.method != MovementEvidenceMethod::Pin || evidence.pin_proof.is_some() {
            return Err(Fault::invalid("evidence"));
        }
        // A PIN from the app counts only with the signature of the phone key (PRF-015).
        let signature = evidence
            .signature
            .as_ref()
            .ok_or(MovementError::ApprovalInvalid)?;
        let key = key_of(admitted.key())?;
        let principal = format!("customer:{}", customer.party);
        let (customer_ref, asked, hash) = (&customer, &request, approved.hash);
        let boundary = Boundary::new("movement.ApproveWithPin", "store2", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let content = ctx
            .transaction_boxed(Cause::operation("movement.ApproveWithPin"), |tx| {
                let principal = principal.clone();
                Box::pin(async move {
                    // A repeat answers the first movement; the PIN is not compared again.
                    if tx.optional::<FindKey>((&principal, key)).await?.is_some() {
                        return Ok::<_, Fault>(None);
                    }
                    let content = self.offered(tx, customer_ref, asked, hash).await?;
                    Ok(Some(content))
                })
            })
            .await?;
        if let Some(content) = content {
            let phone_key = admitted.evidence().session();
            let phone_key = phone_key.ok_or(Fault::General(GeneralError::NotAuthenticated))?;
            let seen = shown(&evidence.shown)?;
            let sealed = SealedPin {
                party: customer.party,
                device: customer.device,
                phone_key: phone_key.phone_key().as_str(),
                envelope: request.envelope.as_str(),
                content: &content,
                shown: &seen,
                signature: signature.as_str(),
            };
            let boundary = Boundary::new("movement.ApproveWithPin", "send", Moment::BeforeSending);
            self.boundaries.step_boundary(boundary);
            let checked = self.parts.pins.check(sealed).await;
            checked.map_err(|refused| Fault::Pin(Box::new(refused)))?;
        }
        let submit = SubmitRequest {
            quote_id: request.quote_id,
            proofs: Vec::new(),
            confirm_duplicate: request.confirm_duplicate,
            note_ref: None,
        };
        let operation = "movement.ApproveWithPin";
        let movement = self
            .accept(ctx, (&customer.asker(), &approved), key, &submit, operation)
            .await?;
        Ok(ApproveWithPinResponse {
            movement,
            permit: None,
        })
    }

    /// The content of the open quote of this customer, if the evidence and the approval of
    /// the call are of exactly it.
    async fn offered(
        &self,
        tx: &mut Tx<'_>,
        customer: &Customer,
        request: &ApproveWithPinRequest,
        approved: [u8; 32],
    ) -> Result<String, Fault> {
        let quote: QuoteId = request.quote_id;
        let found = tx.optional::<FindQuote>((row(quote.to_bytes()),)).await?;
        let found = found
            .filter(|q| q.2 == customer.party.to_string() && q.12 > self.now())
            .ok_or(MovementError::QuoteExpired)?;
        let destination = kit_ids::WalletId::from_bytes(*found.4.as_bytes());
        let destination = destination.map_err(|_| Fault::Damaged("wallet"))?;
        let to = self.parts.directory.wallet(tx, destination).await?;
        let to = to.ok_or(MovementError::DestinationNotUsable)?;
        let currency =
            kit_money::Currency::parse(&found.6).map_err(|_| Fault::Damaged("currency"))?;
        let until = Instant::from_unix_millis(found.12).map_err(|_| Fault::Damaged("instant"))?;
        let (reference, until_text) = (quote.to_string(), until.to_string());
        let payment = Payment {
            whom: None,
            // A PIN approval of an exchange is not built: without the rows of the rate it
            // never matches, and is refused.
            exchange: None,
            ends: None,
            act: act(&found.0),
            quote: &reference,
            until: &until_text,
            amount: Money::new(currency, found.7),
            to_account: &to.number,
            to_name: &to.name,
            charges: Money::new(currency, found.10).checked_add(Money::new(currency, found.11))?,
            total: Money::new(currency, found.9),
        };
        let content = canonical(&payment);
        let hash = tx.optional::<HashOf>((&content,)).await?;
        let same = hash.is_some_and(|(hash,)| hash.as_bytes() == &approved);
        if !same || request.evidence.content != object(&payment, until)? {
            return Err(MovementError::ApprovalInvalid.into());
        }
        Ok(content)
    }

    /// The second person approves or declines a movement that waits for them.
    ///
    /// # Errors
    /// `NotFound` for who may not decide it, `ApprovalInvalid` for the initiator, the same
    /// phone, other content, a used approval, a second decision and the end of the time.
    pub async fn decide_approval(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecideApproval>,
        request: DecideApprovalRequest,
    ) -> Result<DecideApprovalResponse, Fault> {
        if request.decision == MovementDecision::Claim {
            return self.claim(ctx, admitted, &request).await;
        }
        if let MovementWaiting::MandateId(mandate) = request.waiting {
            return self.decide_mandate(ctx, admitted, mandate, &request).await;
        }
        let decision = decision(admitted, &request)?;
        let asked = &decision;
        let cause = Cause::operation("movement.DecideApproval");
        self.learn_owners(ctx, decision.movement, "movement.DecideApproval")
            .await?;
        let boundary = Boundary::new("movement.DecideApproval", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let late = ctx
            .transaction_boxed(cause, |tx| Box::pin(self.decide_in(tx, asked)))
            .await?;
        if late {
            return Err(MovementError::ApprovalInvalid.into());
        }
        if decision.approval.is_some() {
            self.point()?;
            self.carry_out(ctx, decision.movement, cause, None)
                .await
                .map_err(|fault| Fault::Unsettled(decision.movement, Box::new(fault)))?;
        }
        let mut movement: Movement = self.movement(ctx, decision.movement).await?;
        movement.note_ref = None;
        movement.initiator.device_id = None;
        Ok(DecideApprovalResponse {
            movement: Some(movement),
            mandate: None,
        })
    }

    /// Whether this person may decide it as the second one, and until when it can be decided;
    /// nothing for a movement that asks nobody else.
    pub(crate) async fn may_second(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        me: PartyId,
    ) -> Result<Option<(bool, i64)>, Fault> {
        let need = self.need(tx, stored).await?;
        let Some((rule, until, named)) = need else {
            return Ok(None);
        };
        let may = if named.is_empty() {
            let directory = &self.parts.directory;
            directory.may_decide(tx, stored.party, &rule, me).await?
        } else {
            // Named with the quote, and still a holder.
            let from = self.parts.directory.wallet(tx, stored.source).await?;
            named.contains(&me) && from.is_some_and(|from| from.holders.contains(&me))
        };
        Ok(Some((may, until)))
    }

    /// The movement that this person may decide, with the facts of its receiver.
    async fn waiting_for(
        &self,
        tx: &mut Tx<'_>,
        decision: &Decision,
    ) -> Result<(Stored, Receiver, i64), Fault> {
        let unknown = || Fault::General(GeneralError::NotFound);
        let ids = [row(decision.movement.to_bytes())];
        tx.lock::<LockMovement>(&ids).await?;
        let stored = load(tx, decision.movement).await?.ok_or_else(unknown)?;
        let (may, until) = self
            .may_second(tx, &stored, decision.me)
            .await?
            .ok_or_else(unknown)?;
        // The initiator is told that they must differ; a stranger learns nothing.
        if decision.me == stored.party {
            return Err(MovementError::ApprovalInvalid.into());
        }
        if !may {
            return Err(unknown());
        }
        let initiators = stored.movement.initiator.device_id;
        if initiators.is_some_and(|device| device.to_string() == decision.device) {
            return Err(MovementError::ApprovalInvalid.into());
        }
        // Money sent out asks nobody else, so what waits is between wallets.
        let destination = crate::stored::wallet(stored.destination)?;
        let to = self.parts.directory.wallet(tx, destination).await?;
        let to = to.ok_or(MovementError::DestinationNotUsable)?;
        Ok((stored, receiver(to), until))
    }

    /// Whether the hash of this content is the approved one.
    pub(crate) async fn confirmed(
        &self,
        tx: &mut Tx<'_>,
        content: &str,
        approved: [u8; 32],
    ) -> Result<bool, Fault> {
        let hash = tx.optional::<HashOf>((content,)).await?;
        Ok(hash.is_some_and(|(hash,)| hash.as_bytes() == &approved))
    }

    /// Records the decision; true if the time has ended, after which the movement is expired.
    async fn decide_in(&self, tx: &mut Tx<'_>, decision: &Decision) -> Result<bool, Fault> {
        use MovementState::{AwaitingApproval, Cancelled};
        let (stored, to, until) = self.waiting_for(tx, decision).await?;
        let now = self.now();
        let waiting = stored.movement.state == AwaitingApproval;
        if waiting && now >= until {
            self.ended(tx, decision.movement, MovementState::Expired, None)
                .await?;
            return Ok(true);
        }
        let (approval, hash, word) = if let Some((id, approved, seen_act)) = &decision.approval {
            let (content, _) = self.written(tx, &stored, &to).await?;
            let hash = tx.optional::<HashOf>((&content,)).await?;
            let same = hash.is_some_and(|(hash,)| hash.as_bytes() == approved);
            if !same || act(stored.movement.movement_type.as_str()) != seen_act {
                return Err(MovementError::ApprovalInvalid.into());
            }
            (*id, Some(Digest::new(*approved)), "approve")
        } else {
            let id = ApprovalId::new(&*self.parts.clock, &*self.parts.random);
            (id, None, "decline")
        };
        let asked = (
            row(decision.movement.to_bytes()),
            row(approval.to_bytes()),
            &*decision.me.to_string(),
            decision.device.as_str(),
            word,
            hash,
            now,
            decision.session,
            decision.phone_key.as_str(),
        );
        let outcome = tx.optional::<Decide>(asked).await?;
        match outcome.as_ref().map(|(outcome,)| outcome.as_str()) {
            Some("recorded") if hash.is_none() => {
                let by = EntityRef::parse(&decision.me.to_string())
                    .map_err(|_| Fault::Damaged("party"))?;
                self.ended(tx, decision.movement, Cancelled, Some(by))
                    .await?;
                Ok(false)
            }
            Some("recorded" | "known") => Ok(false),
            _ => Err(MovementError::ApprovalInvalid.into()),
        }
    }

    /// Ends a movement that waits for the second person, with its event.
    pub(crate) async fn ended(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        to: MovementState,
        by: Option<EntityRef>,
    ) -> Result<(), Fault> {
        let from = MovementState::AwaitingApproval;
        step(tx, id, (from, to), None, self.now()).await?;
        let done = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        publish_ended(tx, &done, by).await
    }

    /// Ends what has waited too long for a second person, at most `page` of them.
    pub(crate) async fn expire(&self, ctx: &mut Context, page: u16) -> Result<(), Fault> {
        let asked = (self.now(), i64::from(page.max(1)));
        let overdue = ctx
            .read_boxed(|rx| Box::pin(rx.all::<Overdue>(asked)))
            .await?;
        for (id,) in overdue {
            let id = MovementId::from_bytes(*id.as_bytes());
            let id = id.map_err(|_| Fault::Damaged("movement"))?;
            let boundary = Boundary::new("movement.Expire", "store", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            ctx.transaction_boxed(Cause::job("movement.Resume"), |tx| {
                Box::pin(async move {
                    let ids = [row(id.to_bytes())];
                    let states = tx.lock::<LockMovement>(&ids).await?;
                    let waiting = MovementState::AwaitingApproval.code();
                    let still = states
                        .iter()
                        .any(|(state,)| state.as_deref() == Some(waiting));
                    if still {
                        self.ended(tx, id, MovementState::Expired, None).await?;
                    }
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }
}

pub(crate) fn receiver(to: WalletFacts) -> Receiver {
    Receiver {
        owner: to.owner,
        account: to.number.clone(),
        name: to.name,
        counterparty: to.number,
        limits: Some(to.limits),
    }
}

fn decision(
    admitted: &Admitted<op::DecideApproval>,
    request: &DecideApprovalRequest,
) -> Result<Decision, Fault> {
    let customer = Customer::of(admitted)?;
    let MovementWaiting::MovementId(movement) = request.waiting else {
        return Err(MovementError::TypeNotAvailable.into());
    };
    // The approval is that of the call; a second one is not taken on trust.
    if !request.evidence.is_empty() || request.wallet_id.is_some() {
        return Err(Fault::invalid("evidence"));
    }
    let approval = match request.decision {
        MovementDecision::Approve => {
            admitted
                .demand(&[Approval::Approve])
                .map_err(Fault::General)?;
            let approved = proof(admitted)?;
            let seen = admitted.evidence().approval();
            let seen = seen.ok_or(Fault::General(GeneralError::ApprovalRequired))?;
            Some((seen.id(), approved.hash, seen.act().as_str().to_owned()))
        }
        MovementDecision::Decline => None,
        MovementDecision::Claim => return Err(MovementError::TypeNotAvailable.into()),
    };
    Ok(Decision {
        movement,
        me: customer.party,
        device: customer.device.to_string(),
        session: row(customer.session.to_bytes()),
        phone_key: customer.phone_key,
        approval,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{MovementShown, shown};

    // Verifies: PRF-015.
    #[test]
    fn what_was_shown_is_written_as_the_phone_signs_it() {
        let hash = |pair: &str| kit_contract::Hash::parse(&pair.repeat(32)).unwrap();
        let seen = MovementShown {
            release: hash("11"),
            language: kit_contract::Language::parse("en").unwrap(),
            lines: hash("22"),
        };
        let written = shown(&seen).unwrap();
        let read = proofs::Shown::read(written.as_bytes()).unwrap();
        assert_eq!(read.lines.as_bytes(), &[0x22; 32]);
        assert_eq!(read.write().unwrap(), written);
    }
}
