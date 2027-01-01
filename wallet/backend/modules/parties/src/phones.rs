// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Phone numbers: a change with its waiting time, and the claim of a number that a network has
//! given to somebody else (PTY-020 to PTY-025). No answer tells whose a number is.

use kit_contract::{Caller, Module, PersonalText, Principal, Token};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, PartyId};

use crate::keys::KeyKind;
use crate::module::{party_of, row};
use crate::queries::{
    AdvanceClaims, CancelChange, ClaimValue, CompleteChange, ConfirmClaim, DecideClaim, DueChange,
    EndUnproven, OpenClaim, RequestChange,
};
use crate::register::clear;
use crate::seal::{seal, unseal};
use crate::{
    CancelPhoneChangeRequest, CancelPhoneChangeResponse, ChangePhoneRequest, ChangePhoneResponse,
    ClaimNumberRequest, ClaimNumberResponse, ConfirmNumberRequest, ConfirmNumberResponse,
    DecideNumberClaimRequest, DecideNumberClaimResponse, Fault, Parties, PartyClaimState,
    PartyError, PartyEvent, PartyNumberClaimed, PartyNumberDecision, PartyPhoneChangeStarted,
    PartyPhoneChangeState, PartyPhoneChanged,
};

/// A claim as the database answers it.
struct Claim {
    outcome: String,
    state: Option<String>,
    deadline: Option<Instant>,
}

/// A customer acts for itself only, and only these modules act for a person.
fn may_act(caller: &Principal, party: PartyId, modules: &[Module]) -> Result<(), Fault> {
    let allowed = match caller.caller() {
        Caller::Customer => caller.party() == Some(party),
        Caller::Staff => true,
        _ => caller
            .calling_module()
            .is_some_and(|module| modules.contains(&module)),
    };
    if allowed {
        Ok(())
    } else {
        Err(PartyError::CallerNotAllowed.into())
    }
}

fn seconds(time: core::time::Duration) -> i64 {
    i64::try_from(time.as_secs()).unwrap_or(i64::MAX)
}

fn instant(text: Option<String>) -> Result<Option<Instant>, Fault> {
    text.map(|t| Instant::parse(&t).map_err(|_| Fault::Damaged("time")))
        .transpose()
}

impl Parties {
    async fn proven(
        &self,
        party: PartyId,
        number: &str,
        proof: Option<&Token>,
    ) -> Result<(), Fault> {
        match proof {
            Some(proof) if self.proofs.proves(party, number, proof).await => Ok(()),
            _ => Err(PartyError::ProofMissing.into()),
        }
    }

    /// Opens a claim on a number that another party holds, and tells the holder once.
    async fn claim(
        &self,
        tx: &mut Tx<'_>,
        claimant: PartyId,
        number: &str,
    ) -> Result<Claim, Fault> {
        let key = self.locked_key(tx, claimant, KeyKind::Contact).await?;
        let sealed = seal(&key, claimant, "number_claim.value", number)?;
        let hash = self.sealer.hash(&["phone", number]);
        let wait = seconds(self.settings.claim_holder_period);
        let params = (row(claimant), &*hash, &*sealed, wait);
        let found = tx.optional::<OpenClaim>(params).await?;
        let (outcome, holder, state, deadline) = found.ok_or(Fault::Damaged("outcome"))?;
        let deadline = instant(deadline)?;
        if outcome == "opened" {
            let (Some(holder), Some(deadline_at)) = (holder, deadline) else {
                return Err(Fault::Damaged("claim"));
            };
            let holder_id = party_of(holder)?;
            let event = PartyNumberClaimed {
                holder_id,
                claimant_id: claimant,
                deadline_at,
            };
            self.tell(tx, holder_id, PartyEvent::NumberClaimed(event))
                .await?;
        }
        Ok(Claim {
            outcome,
            state,
            deadline,
        })
    }

    /// The claim that follows a proof of a number that is taken.
    pub(crate) async fn open_claim(
        &self,
        tx: &mut Tx<'_>,
        claimant: PartyId,
        number: &str,
    ) -> Result<(), Fault> {
        self.claim(tx, claimant, number).await.map(|_| ())
    }

    pub(crate) async fn change_phone_in(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        request: &ChangePhoneRequest,
    ) -> Result<ChangePhoneResponse, Fault> {
        let party = request.party_id;
        may_act(caller, party, &[Module::Identity])?;
        if caller.caller() == Caller::Staff && request.reason_code.is_none() {
            return Err(Fault::field("reason_code"));
        }
        let number = crate::normal::phone(clear(&request.new_number))?;
        self.proven(party, number, request.proof.as_ref()).await?;
        let key = self.locked_key(tx, party, KeyKind::Contact).await?;
        let sealed = seal(&key, party, "phone_change.new_value", number)?;
        let hash = self.sealer.hash(&["phone", number]);
        let wait = seconds(self.settings.cooling_off);
        let params = (row(party), self.new_row(), &*sealed, &*hash, wait);
        let found = tx.optional::<RequestChange>(params).await?;
        let (outcome, effective) = found.ok_or(Fault::Damaged("outcome"))?;
        let effective_at = instant(effective)?;
        match outcome.as_str() {
            "done" => {}
            "open" => return Err(PartyError::ChangeAlreadyOpen { effective_at }.into()),
            "taken" => {
                self.open_claim(tx, party, number).await?;
                return Err(PartyError::NumberInUse.into());
            }
            "not_found" => return Err(PartyError::PartyNotFound.into()),
            _ => return Err(PartyError::StateNotAllowed.into()),
        }
        let event = PartyPhoneChangeStarted {
            party_id: party,
            effective_at,
        };
        self.tell(tx, party, PartyEvent::PhoneChangeStarted(event))
            .await?;
        Ok(ChangePhoneResponse {
            state: PartyPhoneChangeState::CoolingOff,
            effective_at,
        })
    }

    pub(crate) async fn cancel_phone_change_in(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        request: &CancelPhoneChangeRequest,
    ) -> Result<CancelPhoneChangeResponse, Fault> {
        may_act(caller, request.party_id, &[Module::Identity, Module::Risk])?;
        let found = tx
            .optional::<CancelChange>((row(request.party_id),))
            .await?;
        match found.as_ref().map(|(o,)| o.as_str()) {
            Some("done") => Ok(CancelPhoneChangeResponse {
                state: PartyPhoneChangeState::Cancelled,
            }),
            _ => Err(PartyError::StateNotAllowed.into()),
        }
    }

    pub(crate) async fn claim_number_in(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        request: &ClaimNumberRequest,
    ) -> Result<ClaimNumberResponse, Fault> {
        let claimant = request.claimant_id;
        may_act(caller, claimant, &[Module::Identity, Module::Onboarding])?;
        let number: &PersonalText = &request.number;
        let number = crate::normal::phone(clear(number))?;
        self.proven(claimant, number, Some(&request.proof)).await?;
        let claim = self.claim(tx, claimant, number).await?;
        match claim.outcome.as_str() {
            "opened" | "same" => {}
            "busy" => return Err(PartyError::NumberInUse.into()),
            _ => return Err(PartyError::StateNotAllowed.into()),
        }
        let state = claim.state.as_deref().and_then(PartyClaimState::of);
        Ok(ClaimNumberResponse {
            state: state.ok_or(Fault::Damaged("state"))?,
            deadline_at: claim.deadline.ok_or(Fault::Damaged("time"))?,
        })
    }

    pub(crate) async fn confirm_number_in(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        request: &ConfirmNumberRequest,
    ) -> Result<ConfirmNumberResponse, Fault> {
        may_act(caller, request.holder_id, &[Module::Identity])?;
        let check = seconds(self.settings.claim_check_lifetime);
        let (holder, claimant) = (row(request.holder_id), row(request.claimant_id));
        let params = (holder, claimant, request.still_holder, check);
        let found = tx.optional::<ConfirmClaim>(params).await?;
        let state = found.and_then(|(outcome,)| PartyClaimState::of(&outcome));
        Ok(ConfirmNumberResponse {
            state: state.ok_or(PartyError::StateNotAllowed)?,
        })
    }

    pub(crate) async fn decide_number_claim_in(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        request: &DecideNumberClaimRequest,
    ) -> Result<DecideNumberClaimResponse, Fault> {
        if caller.caller() != Caller::Staff {
            return Err(PartyError::CallerNotAllowed.into());
        }
        let check = seconds(self.settings.claim_check_lifetime);
        tx.optional::<AdvanceClaims>((check,)).await?;
        let (holder, claimant) = (request.holder_id, request.claimant_id);
        let ids = (row(holder), row(claimant));
        let transfer = request.decision == PartyNumberDecision::Transfer;
        let sealed = if transfer {
            let key = self.locked_key(tx, claimant, KeyKind::Contact).await?;
            let found = tx.optional::<ClaimValue>(ids).await?;
            let (value,) = found.ok_or(PartyError::StateNotAllowed)?;
            let number = unseal(&key, claimant, "number_claim.value", &value)?;
            seal(&key, claimant, "contact.value", &number)?
        } else {
            Vec::new()
        };
        let actor = caller.name();
        let reason = request.reason_code.as_str();
        let params = (
            ids.0,
            ids.1,
            transfer,
            self.new_row(),
            &*sealed,
            &*actor,
            reason,
        );
        let found = tx.optional::<DecideClaim>(params).await?;
        let state = found.and_then(|(outcome,)| PartyClaimState::of(&outcome));
        // `taken` and `state` are no states of a claim.
        let state = state.ok_or(PartyError::StateNotAllowed)?;
        if state == PartyClaimState::Transferred {
            self.phone_changed(tx, holder).await?;
            self.phone_changed(tx, claimant).await?;
        }
        Ok(DecideNumberClaimResponse { state })
    }

    async fn phone_changed(&self, tx: &mut Tx<'_>, party: PartyId) -> Result<(), Fault> {
        let event = PartyPhoneChanged {
            party_id: party,
            effective_at: self.clock.now(),
        };
        self.tell(tx, party, PartyEvent::PhoneChanged(event)).await
    }

    /// Moves due claims and ends one due change; whether there may be another.
    pub(crate) async fn advance_phones(&self, ctx: &mut Context) -> Result<bool, Fault> {
        let boundary = Boundary::new("party.AdvancePhones", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::job("party.Phones"), |tx| {
            Box::pin(async move {
                let check = seconds(self.settings.claim_check_lifetime);
                tx.optional::<AdvanceClaims>((check,)).await?;
                let lifetime = seconds(self.settings.contact_proof_lifetime);
                let ended = tx.all::<EndUnproven>((lifetime,)).await?;
                for (party, kind) in &ended {
                    self.changed(tx, party_of(*party)?, kind).await?;
                }
                let Some((change, party, value)) = tx.optional::<DueChange>(()).await? else {
                    return Ok(!ended.is_empty());
                };
                let party = party_of(party)?;
                let key = self.locked_key(tx, party, KeyKind::Contact).await?;
                let number = unseal(&key, party, "phone_change.new_value", &value)?;
                let sealed = seal(&key, party, "contact.value", &number)?;
                let params = (change, self.new_row(), &*sealed);
                let found = tx.optional::<CompleteChange>(params).await?;
                if found.is_some_and(|(outcome,)| outcome == "completed") {
                    self.phone_changed(tx, party).await?;
                }
                Ok(true)
            })
        })
        .await
    }
}
