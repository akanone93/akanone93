// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Duplicate cases, merging and death (PTY-030 to PTY-035, PTY-090, PTY-091). A merge moves
//! what identifies a person and no money; no operation reverses it.

use kit_contract::{Caller, Code, EntityRef, Principal};
use kit_db::Tx;
use kit_errors::GeneralError;
use kit_ids::PartyId;

use crate::keys::KeyKind;
use crate::module::{party_of, row};
use crate::queries::{
    CancelDeath, DecideDuplicate, MergeExecute, MergeStep, MovableContacts, MovableNumbers,
    RecordDeath, ReportByNominee, StateOf, Survivor,
};
use crate::register::clear;
use crate::seal::{seal, unseal};
use crate::{
    CancelDeathRequest, CancelDeathResponse, DecideDuplicateRequest, DecideDuplicateResponse,
    Fault, MergeRequest, MergeResponse, Parties, PartyDuplicateDecision, PartyDuplicateState,
    PartyError, PartyEvent, PartyMerged, PartyState, PartyStatusChanged, ReportDeathRequest,
    ReportDeathResponse,
};

/// The name of a member of staff; nobody else decides about duplicates.
fn staff(caller: &Principal) -> Result<String, Fault> {
    let id = caller.staff_id().ok_or(PartyError::CallerNotAllowed)?;
    Ok(id.to_string())
}

impl Parties {
    /// The party that stands for this ID (PTY-035).
    pub(crate) async fn survivor(&self, tx: &mut Tx<'_>, party: PartyId) -> Result<PartyId, Fault> {
        match tx.optional::<Survivor>((row(party),)).await? {
            Some((id,)) => party_of(id),
            None => Ok(party),
        }
    }

    pub(crate) async fn decide_duplicate_in(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        request: &DecideDuplicateRequest,
    ) -> Result<DecideDuplicateResponse, Fault> {
        let actor = staff(caller)?;
        let refuse = request.decision == PartyDuplicateDecision::RefuseMerge;
        let reason = request.reason_code.as_str();
        let (a, b) = (row(request.party_a), row(request.party_b));
        let params = (a, b, refuse, &*actor, reason);
        let found = tx.optional::<DecideDuplicate>(params).await?;
        let state = found.and_then(|(outcome,)| PartyDuplicateState::of(&outcome));
        Ok(DecideDuplicateResponse {
            state: state.ok_or(PartyError::StateNotAllowed)?,
        })
    }

    /// The first call of a member of staff proposes, the call of a second one merges.
    pub(crate) async fn merge_in(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        request: &MergeRequest,
    ) -> Result<MergeResponse, Fault> {
        let actor = staff(caller)?;
        let (alias, surviving) = (request.alias_id, request.surviving_id);
        let params = (row(alias), row(surviving), &*actor);
        let step = tx.optional::<MergeStep>(params).await?;
        let state = match step.as_ref().map(|(s,)| s.as_str()) {
            Some("proposed") => PartyDuplicateState::MergeProposed,
            Some("ready") => {
                let reason = request.reason_code.as_str();
                self.execute(tx, (alias, surviving), &actor, reason).await?;
                PartyDuplicateState::Merged
            }
            Some("same_person") => return Err(PartyError::SecondPersonRequired.into()),
            Some("conflict") => return Err(Fault::General(GeneralError::ChangedMeanwhile)),
            _ => return Err(PartyError::StateNotAllowed.into()),
        };
        Ok(MergeResponse {
            surviving_id: surviving,
            state,
        })
    }

    /// Seals what moves anew with the keys of the survivor and moves it.
    async fn execute(
        &self,
        tx: &mut Tx<'_>,
        (alias, surviving): (PartyId, PartyId),
        actor: &str,
        reason: &str,
    ) -> Result<(), Fault> {
        let contacts = tx.all::<MovableContacts>((row(alias),)).await?;
        let mut old = Vec::new();
        let (mut new, mut values) = (Vec::new(), Vec::new());
        for (id, value) in contacts {
            // Phone and email are sealed with the contact key, an address with the other.
            let from = self.locked_key(tx, alias, KeyKind::Contact).await?;
            let (opened, kind) = if let Ok(text) = unseal(&from, alias, "contact.value", &value) {
                (text, KeyKind::Contact)
            } else {
                let from = self.locked_key(tx, alias, KeyKind::Protected).await?;
                let text = unseal(&from, alias, "contact.value", &value)?;
                (text, KeyKind::Protected)
            };
            let to = self.locked_key(tx, surviving, kind).await?;
            old.push(id);
            new.push(self.new_row());
            values.push(seal(&to, surviving, "contact.value", &opened)?);
        }
        let numbers = tx
            .all::<MovableNumbers>((row(alias), row(surviving)))
            .await?;
        let (mut registers, mut sealed) = (Vec::new(), Vec::new());
        if !numbers.is_empty() {
            let from = self.locked_key(tx, alias, KeyKind::Protected).await?;
            let to = self.locked_key(tx, surviving, KeyKind::Protected).await?;
            for (register, number) in numbers {
                let opened = unseal(&from, alias, "identity_number.number", &number)?;
                sealed.push(seal(&to, surviving, "identity_number.number", &opened)?);
                registers.push(register);
            }
        }
        let params = (
            row(alias),
            row(surviving),
            actor,
            reason,
            &old[..],
            &new[..],
            &values[..],
            &registers[..],
            &sealed[..],
        );
        let done = tx.optional::<MergeExecute>(params).await?;
        if done.is_none_or(|(outcome,)| outcome != "merged") {
            return Err(Fault::Damaged("merge"));
        }
        let event = PartyMerged {
            alias_id: alias,
            surviving_id: surviving,
        };
        self.tell(tx, surviving, PartyEvent::Merged(event)).await
    }

    /// The report of an active nominee. It changes no state (PTY-090).
    async fn report_by_nominee(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        request: &ReportDeathRequest,
    ) -> Result<ReportDeathResponse, Fault> {
        let nominee = caller.party().ok_or(PartyError::NoRightToAct)?;
        let party = self.survivor(tx, request.party_id).await?;
        let documents: Vec<&str> = request.document_refs.iter().map(clear).collect();
        let found = tx.optional::<StateOf>((row(party),)).await?;
        found.ok_or(PartyError::NoRightToAct)?;
        let head = self.head(tx, party).await?;
        let key = self.sealer.open(party, KeyKind::Protected, &head.protected);
        let key = key.await?;
        let sealed = seal(&key, party, "death_report.documents", &documents.join("\n"))?;
        let params = (row(party), row(nominee), &*sealed);
        let found = tx.optional::<ReportByNominee>(params).await?;
        let state = found.and_then(|(state,)| PartyState::of(&state));
        Ok(ReportDeathResponse {
            state: state.ok_or(PartyError::NoRightToAct)?,
        })
    }

    /// Records a death that staff saw in a document.
    pub(crate) async fn report_death_in(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        request: &ReportDeathRequest,
    ) -> Result<ReportDeathResponse, Fault> {
        if caller.caller() == Caller::Customer {
            return self.report_by_nominee(tx, caller, request).await;
        }
        if caller.caller() != Caller::Staff {
            return Err(PartyError::NoRightToAct.into());
        }
        let actor = staff(caller)?;
        let documents: Vec<&str> = request.document_refs.iter().map(clear).collect();
        if documents.is_empty() || documents.iter().any(|d| d.is_empty()) {
            return Err(PartyError::ProofMissing.into());
        }
        let party = self.survivor(tx, request.party_id).await?;
        let key = self.locked_key(tx, party, KeyKind::Protected).await?;
        let joined = documents.join("\n");
        let sealed = seal(&key, party, "history.death_document", &joined)?;
        let params = (row(party), &*actor, &*sealed);
        let found = tx.optional::<RecordDeath>(params).await?;
        let (outcome, old) = found.ok_or(Fault::Damaged("outcome"))?;
        match outcome.as_str() {
            "done" => {
                let code = |text: &str| Code::parse(text).map_err(|_| Fault::Damaged("state"));
                let entity = EntityRef::parse(&party.to_string());
                let event = PartyStatusChanged {
                    entity_id: entity.map_err(|_| Fault::Damaged("entity"))?,
                    old_state: code(&old)?,
                    new_state: code("deceased")?,
                    reason_code: request.reason_code.clone(),
                };
                self.tell(tx, party, PartyEvent::StatusChanged(event))
                    .await?;
                self.end_all(tx, party, "deceased", true).await?;
            }
            "same" => {}
            "state" => return Err(PartyError::StateNotAllowed.into()),
            _ => return Err(PartyError::PartyNotFound.into()),
        }
        Ok(ReportDeathResponse {
            state: PartyState::Deceased,
        })
    }

    /// The first member of staff asks, a second one takes the death back (PTY-093).
    pub(crate) async fn cancel_death_in(
        &self,
        tx: &mut Tx<'_>,
        caller: &Principal,
        request: &CancelDeathRequest,
    ) -> Result<CancelDeathResponse, Fault> {
        let actor = staff(caller)?;
        let party = self.survivor(tx, request.party_id).await?;
        let params = (row(party), &*actor, request.reason_code.as_str());
        let found = tx.optional::<CancelDeath>(params).await?;
        let state = match found.as_ref().map(|(outcome,)| outcome.as_str()) {
            Some("proposed") => PartyState::Deceased,
            Some("done") => {
                let change = ("deceased", "restricted");
                self.tell_state(tx, party, change, Some(request.reason_code.clone()))
                    .await?;
                PartyState::Restricted
            }
            Some("same_person") => return Err(PartyError::SecondPersonRequired.into()),
            Some("state") => return Err(PartyError::StateNotAllowed.into()),
            _ => return Err(PartyError::PartyNotFound.into()),
        };
        Ok(CancelDeathResponse { state })
    }

    /// Publishes `party.statusChanged`.
    pub(crate) async fn tell_state(
        &self,
        tx: &mut Tx<'_>,
        party: PartyId,
        (old, new): (&str, &str),
        reason_code: Option<kit_contract::Code>,
    ) -> Result<(), Fault> {
        let code = |text: &str| Code::parse(text).map_err(|_| Fault::Damaged("state"));
        let entity = EntityRef::parse(&party.to_string());
        let event = PartyStatusChanged {
            entity_id: entity.map_err(|_| Fault::Damaged("entity"))?,
            old_state: code(old)?,
            new_state: code(new)?,
            reason_code,
        };
        self.tell(tx, party, PartyEvent::StatusChanged(event)).await
    }
}
