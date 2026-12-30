// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Requests for information and their answers (`RSK-096`). The person asked learns what is
//! needed and by when, and nothing about the case.

use kit_contract::{Admitted, UuidText};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{CaseId, Instant, MovementId, PartyId};

use crate::cases::{self, restricted, staff};
use crate::fault::Fault;
use crate::once::{Once, row, uuid};
use crate::queries::{
    AddEvidenceRow, AddRequest, AnsweredPieces, EndRequest, LeftToWait, OpenRequest, RequestById,
    RequestsDue, ResumeCase, WaitCase,
};
use crate::{
    AnswerInformationRequestRequest, AnswerInformationRequestResponse,
    CloseInformationRequestRequest, CloseInformationRequestResponse, GetInformationRequestRequest,
    GetInformationRequestResponse, RequestInformationRequest, RequestInformationResponse,
    RiskAskedItem, RiskError, RiskEvent, RiskInformationRequested, RiskInformationView, RiskModule,
    RiskRequestState, op,
};

struct Asked {
    case: RowId,
    answer_by: Instant,
    state: String,
}

/// The request of this person; another one's answers as unknown.
async fn own_request(tx: &mut Tx<'_>, id: RowId, own: &str) -> Result<Asked, Fault> {
    let found = tx.optional::<RequestById>((id,)).await?;
    let found = found.filter(|f| f.1 == own);
    let (case, _, _, _, answer_by, state) = found.ok_or(Fault::General(GeneralError::NotFound))?;
    Ok(Asked {
        case,
        answer_by: answer_by.0,
        state,
    })
}

/// Whose matters the signed-in person handles.
fn own_party<O: kit_contract::Declared>(admitted: &Admitted<O>) -> Result<String, Fault> {
    let principal = admitted.principal();
    let whom = principal.acting_for().map(|a| a.whom().to_string());
    let own = whom.or_else(|| principal.party().map(|p| p.to_string()));
    own.ok_or(Fault::General(GeneralError::NotAllowed))
}

impl RiskModule {
    pub(crate) async fn ask_information(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RequestInformation>,
        request: RequestInformationRequest,
    ) -> Result<RequestInformationResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let case = cases::lock(tx, &*self.ports, admitted, request.case_id, false).await?;
        if restricted(&case.kind) {
            return Err(Fault::General(GeneralError::NotFound));
        }
        let waits = tx.optional::<OpenRequest>((case.id,)).await?.is_some();
        if !matches!(case.state.as_str(), "open" | "assigned") || waits {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        let party = request.party_id.to_string();
        if !case.parties.contains(&party) {
            return Err(Fault::invalid("party_id"));
        }
        let mut items: Vec<RiskAskedItem> = request.asked.clone();
        let mut asked: Vec<String> = items.iter().map(|a| a.code().to_owned()).collect();
        asked.sort_unstable();
        asked.dedup();
        if asked.is_empty() {
            return Err(Fault::invalid("asked"));
        }
        items.sort_unstable_by_key(|a| a.code());
        items.dedup();
        let (until, allowance) = self.waits_until(tx, case.id, request.answer_by).await?;
        let id = CaseId::new(&*self.clock, &*self.random);
        let id = RowId::new(id.to_bytes());
        let movement = (case.kind == "held_movement").then_some(&*case.subject);
        let (person, _) = staff(admitted)?;
        let params = (id, case.id, &*party, movement, &*asked, At(until), &*person);
        tx.run::<AddRequest>(params).await?;
        tx.run::<WaitCase>((case.id, At(until), allowance)).await?;
        let shown = UuidText::parse(&uuid(id)).map_err(|_| Fault::Damaged)?;
        let event = RiskEvent::InformationRequested(RiskInformationRequested {
            request_id: shown.clone(),
            party_id: PartyId::parse(&party).map_err(|_| Fault::Damaged)?,
            asked: items,
            answer_by: until,
        });
        kit_events::write(tx, &uuid(id), &event).await?;
        let response = RequestInformationResponse { request_id: shown };
        once.keep(tx, &response).await?;
        Ok(response)
    }

    /// The date of an answer, within what is left of `risk.informationTime`, and the whole
    /// of that time in seconds.
    async fn waits_until(
        &self,
        tx: &mut Tx<'_>,
        case: RowId,
        wanted: Option<Instant>,
    ) -> Result<(Instant, i32), Fault> {
        let allowance = i32::try_from(self.ports.settings().cases.information);
        let allowance = allowance.unwrap_or(i32::MAX).min(2_592_000);
        let left = tx.optional::<LeftToWait>((case, allowance)).await?;
        let left = left.ok_or(Fault::Damaged)?.0;
        let now = self.clock.now().unix_millis();
        let latest = now.saturating_add(left.saturating_mul(1_000));
        let until = wanted.map_or(latest, |a| a.unix_millis().min(latest));
        if until <= now {
            return Err(Fault::invalid("answer_by"));
        }
        let until = Instant::from_unix_millis(until).map_err(|_| Fault::Damaged)?;
        Ok((until, allowance))
    }

    pub(crate) async fn close_request(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CloseInformationRequest>,
        request: CloseInformationRequestRequest,
    ) -> Result<CloseInformationRequestResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let id = row(request.request_id.as_str()).ok_or(Fault::invalid("request_id"))?;
        let found = tx.optional::<RequestById>((id,)).await?;
        let found = found.ok_or(Fault::General(GeneralError::NotFound))?;
        let case = cases::lock(tx, &*self.ports, admitted, cases::case_id(found.0)?, false).await?;
        if tx.run::<EndRequest>((id, "closed")).await? == 0 {
            return Err(Fault::Own(RiskError::RequestClosed));
        }
        tx.run::<ResumeCase>((case.id,)).await?;
        let response = CloseInformationRequestResponse {};
        once.keep(tx, &response).await?;
        Ok(response)
    }

    pub(crate) async fn request_view(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetInformationRequest>,
        request: GetInformationRequestRequest,
    ) -> Result<GetInformationRequestResponse, Fault> {
        let own = own_party(admitted)?;
        let id = row(request.request_id.as_str()).ok_or(Fault::invalid("request_id"))?;
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(
                    async move { rx.optional::<RequestById>((id,)).await.map_err(Fault::from) },
                )
            })
            .await?;
        let found = found.filter(|f| f.1 == own);
        let (_, _, movement, asked, answer_by, state) =
            found.ok_or(Fault::General(GeneralError::NotFound))?;
        let movement = movement.as_deref().map(MovementId::parse).transpose();
        Ok(GetInformationRequestResponse {
            request: RiskInformationView {
                request_id: request.request_id,
                movement_id: movement.map_err(|_| Fault::Damaged)?,
                asked: asked.iter().filter_map(|a| RiskAskedItem::of(a)).collect(),
                answer_by: answer_by.0,
                state: RiskRequestState::of(&state).ok_or(Fault::Damaged)?,
            },
        })
    }

    pub(crate) async fn answer_request(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AnswerInformationRequest>,
        request: AnswerInformationRequestRequest,
    ) -> Result<AnswerInformationRequestResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let own = own_party(admitted)?;
        let id = row(request.request_id.as_str()).ok_or(Fault::invalid("request_id"))?;
        let case = own_request(tx, id, &own).await?.case;
        cases::lock_row(tx, case).await?.ok_or(Fault::Damaged)?;
        // Read again: it may have ended while the case was locked by another.
        let found = own_request(tx, id, &own).await?;
        let now = self.clock.now();
        if found.state != "asked" || found.answer_by <= now {
            return Err(Fault::Own(RiskError::RequestClosed));
        }
        if let Some(text) = &request.text {
            let note = self.text_ref(&uuid(case), text).await?;
            tx.run::<AddEvidenceRow>((case, "note", &note, &own))
                .await?;
        }
        if let Some(file) = &request.file {
            let kept = self.file_ref(&uuid(case), file).await?;
            tx.run::<AddEvidenceRow>((case, "document", &kept, &own))
                .await?;
        }
        let state = if request.send {
            let any = tx.optional::<AnsweredPieces>((case, &own)).await?;
            if !any.is_some_and(|r| r.0) {
                return Err(Fault::invalid("text"));
            }
            tx.run::<EndRequest>((id, "answered")).await?;
            tx.run::<ResumeCase>((case,)).await?;
            RiskRequestState::Answered
        } else {
            RiskRequestState::Asked
        };
        let response = AnswerInformationRequestResponse { state };
        once.keep(tx, &response).await?;
        Ok(response)
    }

    /// A request whose date has passed is closed and its case goes on.
    pub(crate) async fn end_requests(&self, ctx: &mut Context) -> Result<(), Fault> {
        let most = i64::from(self.ports.settings().upkeep_batch);
        let due = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.all::<RequestsDue>((most,)).await.map_err(Fault::from) })
            })
            .await?;
        for (id, case) in due {
            self.boundaries.step_boundary(Boundary::new(
                "risk.info",
                "end_requests 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("risk.EndRequest"), |tx| {
                Box::pin(async move {
                    cases::lock_row(tx, case).await?;
                    if tx.run::<EndRequest>((id, "closed")).await? > 0 {
                        tx.run::<ResumeCase>((case,)).await?;
                    }
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }
}
