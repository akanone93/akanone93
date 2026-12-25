// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Giving, withdrawing and the records that end by themselves (CNS-001 to 025).

use kit_contract::{Admitted, Caller, Code, Wire};
use kit_db::{At, Digest, Tx};
use kit_errors::GeneralError;
use kit_ids::{ConsentId, PartyId};
use kit_jobs::Plan;

use crate::fault::{Fault, read};
use crate::module::ConsentModule;
use crate::ports::{Person, Text};
use crate::queries::{EndReceiver, ExpireDue, Give, Record, Withdraw};
use crate::{
    ConsentError, ConsentEvent, ConsentExpired, ConsentGiven, ConsentMethod, ConsentPurpose,
    ConsentRecord, ConsentWithdrawn, GiveRequest, Storage, WithdrawRequest, op,
};

/// Tells a receiver of a withdrawal until it confirms or the retry period ends.
pub(crate) const TELL_RECEIVER: Plan = Plan::new("consent.TellReceiver").with_attempts(u32::MAX);

/// The word under which the database keeps a value of an enumeration of the interface.
pub(crate) fn word(value: &impl Wire, prefix: &str) -> Result<String, Fault> {
    let written = value.write();
    let name = written.as_str().and_then(|name| name.strip_prefix(prefix));
    Ok(name.ok_or(Fault::Damaged("word"))?.to_ascii_lowercase())
}

/// The proof of a record as it goes into the database.
#[derive(Default)]
struct Proof {
    sealed: Option<Vec<u8>>,
    hash: Option<Digest>,
    /// The approval or the agent, as the method asks.
    by: Option<String>,
}

/// The word of the channel on which a record is given.
fn channel(channel: kit_contract::Channel) -> &'static str {
    match channel {
        kit_contract::Channel::App => "app",
        kit_contract::Channel::Ussd => "ussd",
        kit_contract::Channel::Ops => "ops",
        kit_contract::Channel::Business => "business",
        _ => "api",
    }
}

fn invalid_proof() -> Fault {
    ConsentError::ProofInvalid.into()
}

impl ConsentModule {
    /// The person the data is about, if the caller may act for them, and who gives.
    fn giver(&self, caller: &kit_contract::Principal, party: PartyId) -> Result<PartyId, Fault> {
        let by = match (caller.caller(), caller.party()) {
            (Caller::Customer, Some(own)) => own,
            (Caller::Customer, None) => return Err(ConsentError::RecordNotFound.into()),
            _ => party,
        };
        if by != party {
            let guards = matches!(self.ports.person(party),
                Some(Person::Minor(guardians)) if guardians.contains(&by));
            if !guards {
                return Err(ConsentError::RecordNotFound.into());
            }
        }
        Ok(by)
    }

    /// CNS-073: the consent of a minor needs an active guardian, and an unknown age is a minor.
    fn check_age(&self, party: PartyId, by: PartyId) -> Result<(), Fault> {
        match self.ports.person(party) {
            Some(Person::Adult) if by == party => Ok(()),
            Some(Person::Minor(guardians)) if by != party && guardians.contains(&by) => Ok(()),
            _ => Err(ConsentError::GuardianRequired.into()),
        }
    }

    /// CNS-006 and CNS-007.
    fn proof(
        &self,
        admitted: &Admitted<op::Give>,
        request: &GiveRequest,
        id: &str,
    ) -> Result<Proof, Fault> {
        let caller = admitted.principal();
        let shown = request.proof_ref.as_ref().map(Wire::write);
        let shown = shown.as_ref().and_then(|proof| proof.as_str());
        let sealed = shown.map(|text| self.secrets.seal(id, text)).transpose()?;
        let mut proof = Proof {
            sealed,
            ..Proof::default()
        };
        match (caller.caller(), request.method) {
            (Caller::Customer | Caller::Agent, ConsentMethod::Approval) => {
                admitted.demand(&[kit_contract::Approval::Approve])?;
                let approved = admitted.evidence().approval().ok_or_else(invalid_proof)?;
                proof.by = Some(approved.id().to_string());
            }
            (Caller::Agent, ConsentMethod::AgentAssisted) => {
                let agent = request.agent_id.ok_or_else(invalid_proof)?.to_string();
                let text = shown.ok_or_else(invalid_proof)?;
                let by = caller.name();
                if !self.ports.agent_proof(request.party_id, &by, &agent, text) {
                    return Err(invalid_proof());
                }
                proof.hash = Some(self.secrets.hash("agent", &[text.as_bytes()])?);
                proof.by = Some(agent);
            }
            (Caller::Customer | Caller::System, ConsentMethod::Tick) => {
                shown.ok_or_else(invalid_proof)?;
            }
            _ => return Err(invalid_proof()),
        }
        Ok(proof)
    }

    /// CNS-003: only the current version of the current text of the purpose.
    fn check_text(&self, request: &GiveRequest) -> Result<(), Fault> {
        let current = self
            .ports
            .current_text(request.purpose, request.language.as_str());
        let Some(Text { id, version }) = current else {
            return Err(Fault::invalid("textId"));
        };
        if id != request.text_id.as_str() {
            return Err(Fault::invalid("textId"));
        }
        if version != request.text_version.as_str() {
            let current_version = Code::parse(&version).map_err(|_| Fault::Damaged("version"))?;
            return Err(ConsentError::TextOutdated { current_version }.into());
        }
        Ok(())
    }

    pub(crate) async fn give_record(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::Give>,
        request: &GiveRequest,
    ) -> Result<ConsentRecord, Fault> {
        let caller = admitted.principal();
        let by = self.giver(caller, request.party_id)?;
        let purpose = word(&request.purpose, "CONSENT_PURPOSE_")?;
        let acceptance = matches!(
            request.purpose,
            ConsentPurpose::Terms | ConsentPurpose::PrivacyNotice
        );
        if !acceptance {
            self.check_age(request.party_id, by)?;
        }
        let needs_receiver = matches!(
            request.purpose,
            ConsentPurpose::BureauRequest
                | ConsentPurpose::PartnerShare
                | ConsentPurpose::BiometricCheck
        );
        // CNS-083: one record for one channel group.
        if request.purpose == ConsentPurpose::Marketing && request.scope.len() != 1 {
            return Err(Fault::invalid("scope"));
        }
        if needs_receiver != request.receiver.is_some() {
            return Err(Fault::invalid("receiver"));
        }
        self.check_text(request)?;
        let id = ConsentId::new(&*self.clock, &*self.random).to_string();
        let proof = self.proof(admitted, request, &id)?;
        let mut scope: Vec<String> = request
            .scope
            .iter()
            .map(|s| s.as_str().to_owned())
            .collect();
        scope.sort_unstable();
        scope.dedup();
        let lifetime = (!acceptance && request.purpose != ConsentPurpose::Marketing)
            .then(|| self.ports.settings().lifetime.as_millis())
            .map(|ms| i64::try_from(ms).unwrap_or(i64::MAX));
        let (party, by) = (request.party_id.to_string(), by.to_string());
        let method = word(&request.method, "CONSENT_METHOD_")?;
        let device = caller.device().map(|device| device.id.to_string());
        let params = (
            &*id,
            &*party,
            &*by,
            &*purpose,
            request.text_id.as_str(),
            request.text_version.as_str(),
            request.language.as_str(),
            &*method,
            proof.sealed.as_deref(),
            proof.hash,
            proof.by.as_deref(),
            channel(caller.channel()),
            device.as_deref(),
            request.receiver.as_ref().map_or("", Code::as_str),
            &*scope,
            lifetime,
        );
        let (outcome, record, expired) = tx
            .optional::<Give>(params)
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        if let Some(expired) = expired {
            told_expired(tx, &read(&expired)?).await?;
        }
        if outcome == "CLOSED" {
            return Err(ConsentError::IllegalStateChange.into());
        }
        if outcome == "USED" {
            return Err(invalid_proof());
        }
        let record: ConsentRecord = read(&record.ok_or(Fault::Damaged("record"))?)?;
        if outcome == "NEW" {
            let event = ConsentEvent::Given(ConsentGiven {
                record_id: record.id,
                party_id: record.party_id,
                purpose: record.purpose,
                receiver: record.receiver.clone(),
                scope: record.scope.clone(),
                text_version: record.text_version.clone(),
            });
            kit_events::write(tx, record.party_id, &event).await?;
        }
        Ok(record)
    }

    /// The parties whose records the caller may end; nothing means any.
    async fn may_end(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::Withdraw>,
        record: &str,
    ) -> Result<(Option<Vec<String>>, &'static str), Fault> {
        let caller = admitted.principal();
        match caller.caller() {
            Caller::Customer => {
                let found = tx.optional::<Record>((record,)).await?;
                let (_, party) = found.ok_or(ConsentError::RecordNotFound)?;
                let party: PartyId = party.parse().map_err(|_| Fault::Damaged("party"))?;
                self.giver(caller, party)?;
                Ok((Some(vec![party.to_string()]), "by_person"))
            }
            Caller::Staff => {
                admitted.demand(&[
                    kit_contract::Approval::Permission,
                    kit_contract::Approval::Reason,
                ])?;
                Ok((None, "by_staff"))
            }
            Caller::System => Ok((None, "by_module")),
            _ => Err(GeneralError::NotAllowed.into()),
        }
    }

    pub(crate) async fn withdraw_record(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::Withdraw>,
        request: &WithdrawRequest,
    ) -> Result<ConsentRecord, Fault> {
        let id = request.record_id.to_string();
        let (parties, how) = self.may_end(tx, admitted, &id).await?;
        let reason = request.reason_code.as_ref().map_or(how, Code::as_str);
        let (outcome, record) = tx
            .optional::<Withdraw>((&id, parties.as_deref(), reason))
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        match (outcome.as_str(), record) {
            ("NOT_FOUND", _) => Err(ConsentError::RecordNotFound.into()),
            ("ACCEPTANCE", _) => Err(ConsentError::NotWithdrawable.into()),
            ("ENDED", Some(record)) => read(&record),
            ("DONE", Some(record)) => {
                let record = read(&record)?;
                self.told_withdrawn(tx, &record).await?;
                Ok(record)
            }
            _ => Err(Fault::Damaged("outcome")),
        }
    }

    /// The event of a withdrawal and, where somebody received data, the notice to them.
    pub(crate) async fn told_withdrawn(
        &self,
        tx: &mut Tx<'_>,
        record: &ConsentRecord,
    ) -> Result<(), Fault> {
        let reason = record.end_reason.clone().ok_or(Fault::Damaged("reason"))?;
        let event = ConsentEvent::Withdrawn(ConsentWithdrawn {
            record_id: record.id,
            party_id: record.party_id,
            purpose: record.purpose,
            receiver: record.receiver.clone(),
            reason_code: reason,
        });
        kit_events::write(tx, record.party_id, &event).await?;
        if let Some(receiver) = &record.receiver {
            let due = At(self.clock.now());
            let until = due.later(self.ports.settings().receiver_notice_retry);
            let content = format!(
                "{} {} {}",
                receiver.as_str(),
                record.id,
                until.0.unix_millis()
            );
            kit_jobs::add(
                tx,
                Storage,
                &TELL_RECEIVER,
                record.id,
                content.as_bytes(),
                due,
            )
            .await?;
        }
        Ok(())
    }

    /// CNS-025: ends every record of a receiver that is suspended or removed. The composition
    /// calls it in the transaction in which it takes that report.
    ///
    /// # Errors
    ///
    /// Only that the database did not do the work.
    pub async fn end_receiver(
        &self,
        tx: &mut Tx<'_>,
        receiver: &Code,
    ) -> Result<usize, kit_errors::GeneralError> {
        let ended = async {
            let rows = tx.all::<EndReceiver>((receiver.as_str(),)).await?;
            for (row,) in &rows {
                self.told_withdrawn(tx, &read(row)?).await?;
            }
            Ok::<_, Fault>(rows.len())
        };
        ended
            .await
            .map_err(|_| GeneralError::DependencyUnavailable {
                after: core::time::Duration::from_secs(1),
            })
    }

    /// Ends records whose time has passed, and tells of each.
    pub(crate) async fn expire(&self, tx: &mut Tx<'_>, page: i32) -> Result<usize, Fault> {
        let rows = tx.all::<ExpireDue>((page,)).await?;
        for (row,) in &rows {
            told_expired(tx, &read(row)?).await?;
        }
        Ok(rows.len())
    }
}

async fn told_expired(tx: &mut Tx<'_>, record: &ConsentRecord) -> Result<(), Fault> {
    let event = ConsentEvent::Expired(ConsentExpired {
        record_id: record.id,
        party_id: record.party_id,
        purpose: record.purpose,
    });
    kit_events::write(tx, record.party_id, &event).await?;
    Ok(())
}
