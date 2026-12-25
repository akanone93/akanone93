// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Privacy requests (CNS-040 to 049).

use kit_contract::{Admitted, Approval, Caller, Declared, Wire};
use kit_db::{At, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{ConsentId, PartyId};

use crate::fault::{Fault, read};
use crate::give::word;
use crate::module::ConsentModule;
use crate::once::row_of;
use crate::queries::{
    AddParts, ListRequests, LockRequest, MoveRequest, Request, Restrict, StartRequest,
};
use crate::reads::{page, token};
use crate::{
    CancelPrivacyRequestRequest, ConsentError, ConsentEvent, ConsentPartRequested,
    ConsentPrivacyRequest, ConsentPrivacyRequestFinished, ConsentPrivacyRequestReceived,
    ConsentPurpose, ConsentRequestDecision, ConsentRequestState, ConsentRequestType,
    DecidePrivacyRequestRequest, ListPrivacyRequestsRequest, ListPrivacyRequestsResponse,
    StartPrivacyRequestRequest, op,
};

/// A stored request with what is not part of its answer.
pub(crate) struct Stored {
    pub(crate) request: ConsentPrivacyRequest,
    pub(crate) state: String,
    pub(crate) kind: String,
    pub(crate) version: i64,
    pub(crate) file_expired: bool,
    pub(crate) deadline: At,
}

impl ConsentModule {
    /// The request as it is stored, with what the person and staff wrote opened again.
    pub(crate) async fn stored(&self, tx: &mut Tx<'_>, id: &str) -> Result<Stored, Fault> {
        let row = tx.optional::<Request>((id,)).await?;
        self.opened(id, row.ok_or(ConsentError::RecordNotFound)?)
    }

    fn opened(&self, id: &str, row: crate::queries::RequestRow) -> Result<Stored, Fault> {
        let (json, _, kind, state, version, details, reason, file_expired, deadline) = row;
        let mut value: serde_json::Value =
            serde_json::from_str(&json).map_err(|_| Fault::Damaged("row"))?;
        for (name, sealed) in [("details", details), ("reason", reason)] {
            let object = value.as_object_mut().ok_or(Fault::Damaged("row"))?;
            if let Some(sealed) = sealed {
                let text = self.secrets.open(&format!("{name}:{id}"), &sealed)?;
                object.insert(name.to_owned(), text.into());
            }
        }
        Ok(Stored {
            request: read(&value.to_string())?,
            state,
            kind,
            version,
            file_expired,
            deadline,
        })
    }

    /// Who asks, and whether that proves who they are (CNS-041).
    fn requester<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        party: PartyId,
    ) -> Result<bool, Fault> {
        match admitted.principal().caller() {
            Caller::Customer => {
                self.own(admitted, party)?;
                Ok(admitted.evidence().approval().is_some())
            }
            Caller::Staff => {
                admitted.demand(&[Approval::Permission, Approval::Reason])?;
                let checked = self.ports.identity_checked(party);
                checked
                    .then_some(true)
                    .ok_or_else(|| ConsentError::IdentityNotConfirmed.into())
            }
            _ => Err(GeneralError::NotAllowed.into()),
        }
    }

    pub(crate) async fn start(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::StartPrivacyRequest>,
        request: &StartPrivacyRequestRequest,
    ) -> Result<ConsentPrivacyRequest, Fault> {
        let confirmed = self.requester(admitted, request.party_id)?;
        // CNS-051: a person confirms a deletion by approval, not by a session alone.
        let deletes = request.r#type == ConsentRequestType::Deletion;
        let approved = deletes && admitted.principal().caller() == Caller::Customer;
        if approved {
            admitted.demand(&[Approval::Approve])?;
        }
        let closes = matches!(
            request.r#type,
            ConsentRequestType::Restriction | ConsentRequestType::Objection
        );
        let contract = request
            .purposes
            .iter()
            .any(|p| matches!(p, ConsentPurpose::Terms | ConsentPurpose::PrivacyNotice));
        if closes == request.purposes.is_empty() || contract {
            return Err(Fault::invalid("purposes"));
        }
        let row = RowId::new(ConsentId::new(&*self.clock, &*self.random).to_bytes());
        let id = uuid(row);
        let details = request.details.as_ref().map(Wire::write);
        let details = details
            .as_ref()
            .and_then(|d| d.as_str())
            .map(|d| self.secrets.seal(&format!("details:{id}"), d))
            .transpose()?;
        let purposes = request
            .purposes
            .iter()
            .map(|p| word(p, "CONSENT_PURPOSE_"))
            .collect::<Result<Vec<_>, _>>()?;
        let party = request.party_id.to_string();
        let by = admitted.principal().name();
        let kind = word(&request.r#type, "CONSENT_REQUEST_TYPE_")?;
        let settings = self.ports.settings();
        let deadline = i64::try_from(settings.request_deadline.as_millis()).unwrap_or(i64::MAX);
        let params = (
            row,
            &*party,
            &*by,
            &*kind,
            details.as_deref(),
            &*purposes,
            confirmed,
            deadline,
        );
        let (outcome, found) = tx
            .optional::<StartRequest>(params)
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        if outcome == "OPEN" {
            let request_id = kit_contract::UuidText::parse(&found);
            let request_id = request_id.map_err(|_| Fault::Damaged("request"))?;
            return Err(ConsentError::RequestAlreadyOpen { request_id }.into());
        }
        let stored = self.stored(tx, &found).await?;
        let event = ConsentEvent::PrivacyRequestReceived(ConsentPrivacyRequestReceived {
            request_id: stored.request.id.clone(),
            party_id: request.party_id,
            r#type: request.r#type,
            deadline: stored.deadline.0,
        });
        kit_events::write(tx, request.party_id, &event).await?;
        self.watch_deadline(tx, &found, stored.deadline).await?;
        if approved {
            self.begin_erasure(tx, &found, request.party_id).await?;
            return Ok(self.stored(tx, &found).await?.request);
        }
        Ok(stored.request)
    }

    /// Moves a request and tells of its end. The database refuses a move that §3.2 lacks.
    pub(crate) async fn move_to(
        &self,
        tx: &mut Tx<'_>,
        id: &str,
        state: &str,
        refusal_code: Option<&str>,
        reason: Option<&str>,
    ) -> Result<(), Fault> {
        let sealed = reason
            .map(|r| self.secrets.seal(&format!("reason:{id}"), r))
            .transpose()?;
        let params = (id, state, refusal_code, sealed.as_deref());
        tx.run::<MoveRequest>(params).await?;
        if matches!(state, "refused" | "finished") {
            self.told_finished(tx, id).await?;
        }
        Ok(())
    }

    pub(crate) async fn told_finished(&self, tx: &mut Tx<'_>, id: &str) -> Result<(), Fault> {
        let stored = self.stored(tx, id).await?.request;
        let event = ConsentEvent::PrivacyRequestFinished(ConsentPrivacyRequestFinished {
            request_id: stored.id,
            party_id: stored.party_id,
            r#type: stored.r#type,
            state: stored.state,
            file_ref: stored.file_ref,
        });
        kit_events::write(tx, stored.party_id, &event).await?;
        Ok(())
    }

    /// The locked request; a customer finds only an own one.
    async fn held<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        id: &str,
    ) -> Result<Stored, Fault> {
        let row = row_of(id).ok_or(Fault::invalid("requestId"))?;
        tx.lock::<LockRequest>(&[row]).await?;
        let stored = self.stored(tx, id).await?;
        self.own(admitted, stored.request.party_id)?;
        Ok(stored)
    }

    pub(crate) async fn cancel(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CancelPrivacyRequest>,
        request: &CancelPrivacyRequestRequest,
    ) -> Result<ConsentPrivacyRequest, Fault> {
        let id = request.request_id.as_str();
        let stored = self.held(tx, admitted, id).await?;
        match stored.state.as_str() {
            "refused" => return Ok(stored.request),
            "finished" => return Err(ConsentError::IllegalStateChange.into()),
            _ => {
                self.still_open(tx, id).await?;
                self.move_to(tx, id, "refused", Some("withdrawn"), None)
                    .await?;
            }
        }
        Ok(self.stored(tx, id).await?.request)
    }

    pub(crate) async fn decide(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DecidePrivacyRequest>,
        request: &DecidePrivacyRequestRequest,
    ) -> Result<ConsentPrivacyRequest, Fault> {
        admitted.demand(&[Approval::Permission, Approval::Reason])?;
        let id = request.request_id.as_str();
        let stored = self.held(tx, admitted, id).await?;
        if request.etag.as_str() != stored.version.to_string() {
            return Err(GeneralError::ChangedMeanwhile.into());
        }
        let reason = request.reason.write();
        let reason = reason.as_str().filter(|r| !r.trim().is_empty());
        let reason = reason.ok_or(Fault::invalid("reason"))?;
        match request.decision {
            ConsentRequestDecision::Refuse => {
                let code = request
                    .refusal_code
                    .as_ref()
                    .ok_or(Fault::invalid("refusalCode"))?;
                if matches!(stored.state.as_str(), "finished" | "refused") {
                    return Err(ConsentError::IllegalStateChange.into());
                }
                self.still_open(tx, id).await?;
                self.move_to(tx, id, "refused", Some(code.as_str()), Some(reason))
                    .await?;
            }
            ConsentRequestDecision::Run if stored.kind == "deletion" => {
                // §6: erasure needs two persons of the staff.
                admitted.demand(&[Approval::FourEyes, Approval::Reason])?;
                self.run_erasure(tx, id, &stored).await?;
            }
            ConsentRequestDecision::Run => self.run(tx, id, &stored).await?,
            ConsentRequestDecision::Correct => {
                if stored.kind != "correction" || stored.state != "running" {
                    return Err(ConsentError::IllegalStateChange.into());
                }
                let party = stored.request.party_id;
                if !self.ports.correction_evidenced(party, id) {
                    return Err(ConsentError::ProofInvalid.into());
                }
                self.move_to(tx, id, "finished", None, None).await?;
            }
        }
        Ok(self.stored(tx, id).await?.request)
    }

    /// Starts the work, only for a proven requester.
    async fn run(&self, tx: &mut Tx<'_>, id: &str, stored: &Stored) -> Result<(), Fault> {
        let party = stored.request.party_id;
        match stored.request.state {
            ConsentRequestState::Received => {
                if !self.ports.identity_checked(party) {
                    return Err(ConsentError::IdentityNotConfirmed.into());
                }
                self.move_to(tx, id, "identity_confirmed", None, None)
                    .await?;
            }
            ConsentRequestState::IdentityConfirmed | ConsentRequestState::Waiting => {}
            _ => return Err(ConsentError::IllegalStateChange.into()),
        }
        self.move_to(tx, id, "running", None, None).await?;
        match stored.kind.as_str() {
            "restriction" | "objection" => {
                tx.run::<Restrict>((id,)).await?;
                self.move_to(tx, id, "finished", None, None).await?;
            }
            "copy" | "portability" => {
                let holders = self.ports.holders();
                if holders.is_empty() {
                    // A copy of nothing would be delivered as complete.
                    return Err(Fault::Damaged("holders"));
                }
                tx.run::<AddParts>((id, &holders)).await?;
                let event = ConsentEvent::PartRequested(ConsentPartRequested {
                    request_id: stored.request.id.clone(),
                    party_id: party,
                    r#type: stored.request.r#type,
                });
                kit_events::write(tx, party, &event).await?;
                self.watch_parts(tx, id).await?;
            }
            _ => {}
        }
        Ok(())
    }

    /// One request, for its owner or staff. An expired file is named as such (CNS-045).
    pub(crate) async fn one<O: Declared>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        id: &str,
    ) -> Result<ConsentPrivacyRequest, Fault> {
        let row = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<Request>((id,)).await?) })
            })
            .await?;
        let stored = self.opened(id, row.ok_or(ConsentError::RecordNotFound)?)?;
        self.own(admitted, stored.request.party_id)?;
        if stored.file_expired {
            return Err(ConsentError::FileExpired.into());
        }
        Ok(stored.request)
    }

    pub(crate) async fn requests(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListPrivacyRequests>,
        request: &ListPrivacyRequestsRequest,
    ) -> Result<ListPrivacyRequestsResponse, Fault> {
        let party = match (request.party_id, admitted.principal().party()) {
            (Some(party), _) => {
                self.own(admitted, party)?;
                Some(party.to_string())
            }
            // Without a named party a customer sees the own requests only.
            (None, own) if admitted.principal().caller() == Caller::Customer => {
                Some(own.ok_or(ConsentError::RecordNotFound)?.to_string())
            }
            (None, _) => None,
        };
        let kind = request
            .r#type
            .map(|t| word(&t, "CONSENT_REQUEST_TYPE_"))
            .transpose()?;
        let state = request
            .state
            .map(|s| word(&s, "CONSENT_REQUEST_STATE_"))
            .transpose()?;
        let after = request.page_token.as_ref().map(|t| t.as_str().to_owned());
        let (size, limit) = page(request.page_size);
        let now = self.clock.now();
        let rows = ctx
            .read_boxed(|rx| {
                let (party, kind, state, after) = (&party, &kind, &state, &after);
                Box::pin(async move {
                    let params = (
                        party.as_deref(),
                        kind.as_deref(),
                        state.as_deref(),
                        after.as_deref(),
                        limit,
                    );
                    let found = rx.all::<ListRequests>(params).await?;
                    Ok::<_, Fault>(found)
                })
            })
            .await?;
        let more = rows.len() > size;
        let requests = rows
            .into_iter()
            .take(size)
            .map(|row| {
                let id = read::<ConsentPrivacyRequest>(&row.0)?.id;
                Ok(self.opened(id.as_str(), row)?.request)
            })
            .collect::<Result<Vec<_>, Fault>>()?;
        let last = requests.last().filter(|_| more);
        let next_page_token = last.map(|r| token(r.id.as_str())).transpose()?;
        Ok(ListPrivacyRequestsResponse {
            requests,
            next_page_token,
            as_of: now,
        })
    }
}

/// The usual text form of the 16 bytes of a key.
pub(crate) fn uuid(row: RowId) -> String {
    let number = u128::from_be_bytes(*row.as_bytes());
    let text = format!("{number:032x}");
    let mut out = String::with_capacity(36);
    for (at, c) in text.chars().enumerate() {
        if matches!(at, 8 | 12 | 16 | 20) {
            out.push('-');
        }
        out.push(c);
    }
    out
}
