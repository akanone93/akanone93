// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Complaints as staff work them (SUP-044, SUP-046, SUP-049): answer, escalate, root cause and
//! the list. Who is complained about neither sees nor handles the case.

use kit_contract::{Admitted, Code, EntityRef, Token};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{DisputeId, StaffId};

use crate::case_view::{CaseRow, complaint_id, entity, number_of, party_of, reference_of};
use crate::complaint::changed;
use crate::convo::{row_of_token, seconds};
use crate::dispute_row::subject;
use crate::fault::Fault;
use crate::once::Once;
use crate::queries::{
    AddStep, AnswerCase, AnsweredBefore, ClaimCase, EscalateCase, ListCaseRows, QueueCase,
    SetRootCause,
};
use crate::seal::note_text;
use crate::tell;
use crate::{
    Alert, AnswerComplaintRequest, AnswerComplaintResponse, EscalateRequest, EscalateResponse,
    ListCasesRequest, ListCasesResponse, Ports, RecordRootCauseRequest, RecordRootCauseResponse,
    SupportCase, SupportCaseKind, SupportComplaintAnswered, SupportComplaintEscalated,
    SupportError, SupportEvent, SupportModule, SupportOutcome, op,
};

/// Cases of one page.
const PAGE: usize = 200;

/// The states by which staff may filter.
const STATES: [&str; 13] = [
    "received",
    "checking",
    "waiting_customer",
    "escalated",
    "answered",
    "reopened",
    "closed",
    // Those of a dispute.
    "opened",
    "collecting",
    "waiting_other_side",
    "deciding",
    "decided",
    "appealed",
];

impl<P: Ports> SupportModule<P> {
    /// Whether the member of staff, or a team of theirs, is complained about.
    pub(crate) async fn excluded(&self, staff: StaffId, row: &CaseRow) -> Result<bool, Fault> {
        self.is_excluded(staff, row.about_staff.as_deref(), row.about_team.as_deref())
            .await
    }

    async fn is_excluded(
        &self,
        staff: StaffId,
        about_staff: Option<&str>,
        about_team: Option<&str>,
    ) -> Result<bool, Fault> {
        if about_staff.is_some_and(|a| a == staff.to_string()) {
            return Ok(true);
        }
        let Some(team) = about_team else {
            return Ok(false);
        };
        let view = self.ports.staff_view(staff).await;
        let view = view.ok_or_else(Fault::unanswered)?;
        Ok(view.teams.iter().any(|t| t.as_str() == team))
    }

    /// The refusal of who is excluded from a case. The refused change is rolled back, so the
    /// record of the try stands in a transaction of its own (SUP-049); without it the answer
    /// is the fault of the database, which refuses as well.
    pub(crate) async fn refused_handler(&self, staff: StaffId, case: RowId) -> Fault {
        self.boundaries.step_boundary(Boundary::new(
            "support.cases",
            "refused_handler 1",
            Moment::BeforeSending,
        ));
        let _ = self.ports.alert(Alert::HandlerExcluded(staff)).await;
        match self.record_refusal(staff, case).await {
            Ok(()) => SupportError::HandlerExcluded.into(),
            Err(fault) => fault,
        }
    }

    async fn record_refusal(&self, staff: StaffId, case: RowId) -> Result<(), Fault> {
        let by = staff.to_string();
        let mut own = self.own_context(&by, case)?;
        self.boundaries.step_boundary(Boundary::new(
            "support.cases",
            "record_refusal 1",
            Moment::BeforeChange,
        ));
        own.transaction_boxed(Cause::operation("support.Refused"), |tx| {
            let by = &by;
            Box::pin(async move {
                tx.run::<AddStep>((case, "handling_refused", by, None))
                    .await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Refuses who must not handle the case; the try is recorded.
    async fn may_handle(&self, staff: StaffId, row: &CaseRow) -> Result<(), Fault> {
        if self.excluded(staff, row).await? {
            return Err(self.refused_handler(staff, row.id).await);
        }
        self.not_conflicted(staff, row.party).await
    }

    async fn handled(
        &self,
        tx: &mut Tx<'_>,
        staff: Option<StaffId>,
        id: kit_ids::ComplaintId,
    ) -> Result<(StaffId, CaseRow), Fault> {
        let staff = staff.ok_or_else(Fault::not_found)?;
        let row = self.locked_case(tx, id).await?;
        self.may_handle(staff, &row).await?;
        Ok((staff, row))
    }

    pub(crate) async fn answer_complaint_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AnswerComplaint>,
        request: AnswerComplaintRequest,
    ) -> Result<AnswerComplaintResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let settings = self.settings().await?;
        let staff = admitted.principal().staff_id();
        let id = request.complaint_id;
        let (staff, row) = self.handled(tx, staff, id).await?;
        if request.outcome == SupportOutcome::Withdrawn {
            return Err(Fault::invalid("outcome"));
        }
        // Without a reason and a root cause that exist, nothing is released (SUP-046).
        let known = settings.root_causes.contains(&request.root_cause);
        if !known || request.reason_code.as_str().is_empty() {
            return Err(SupportError::AnswerIncomplete.into());
        }
        let authority = settings.authority.as_deref().filter(|a| !a.is_empty());
        let authority = authority.ok_or_else(Fault::unanswered)?;
        let text = note_text(&request.answer);
        self.staff_text(text).await?;
        let by = staff.to_string();
        let before = tx.optional::<AnsweredBefore>((row.id, &by)).await?;
        if before.is_none_or(|b| b.0) {
            return Err(self.refused_handler(staff, row.id).await);
        }
        match row.state.as_str() {
            "received" | "checking" | "escalated" => {}
            "reopened" => {
                tx.run::<ClaimCase>((row.id, &by)).await?;
            }
            _ => return Err(changed()),
        }
        let reason = request.reason_code.as_str();
        let params = (
            row.id,
            request.outcome.code(),
            reason,
            request.root_cause.as_str(),
            &*by,
            seconds(settings.reopen_window),
        );
        tx.run::<AnswerCase>(params).await?;
        let statement = self
            .add_statement(tx, row.id, "institution", "answer", text, Some(authority))
            .await?;
        let ids = &[row.id][..];
        tx.run::<QueueCase>((ids, "release", "normal", reason, Some(statement)))
            .await?;
        tx.run::<QueueCase>((ids, "withdraw", "normal", "answered", None))
            .await?;
        let event = SupportEvent::ComplaintAnswered(SupportComplaintAnswered {
            complaint_id: id,
            party_id: party_of(row.party)?,
            number: reference_of(&row.number)?,
            outcome: request.outcome,
        });
        tell::complaint(tx, id, event).await?;
        let complaint = self.view_of_case(tx, row.id).await?;
        let answer = AnswerComplaintResponse { complaint };
        once.keep_about(&self.keys, tx, row.id, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn escalate_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::Escalate>,
        request: EscalateRequest,
    ) -> Result<EscalateResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let staff = admitted.principal().staff_id();
        let id = request.complaint_id;
        let (staff, row) = self.handled(tx, staff, id).await?;
        let reason = request.reason_code.as_str();
        let params = (row.id, &*staff.to_string(), reason);
        if tx.run::<EscalateCase>(params).await? == 0 {
            return Err(changed());
        }
        tx.run::<QueueCase>((&[row.id], "queue", "high", reason, None))
            .await?;
        let event = SupportEvent::ComplaintEscalated(SupportComplaintEscalated {
            complaint_id: id,
            party_id: party_of(row.party)?,
            level: 2,
            reason_code: request.reason_code.clone(),
        });
        tell::complaint(tx, id, event).await?;
        let complaint = self.view_of_case(tx, row.id).await?;
        let answer = EscalateResponse { complaint };
        once.keep_about(&self.keys, tx, row.id, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn record_root_cause_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RecordRootCause>,
        request: RecordRootCauseRequest,
    ) -> Result<RecordRootCauseResponse, Fault> {
        let once = Once::of(&self.keys, admitted, &request, 0)?;
        if let Some(first) = once.first(&self.keys, tx).await? {
            return Ok(first);
        }
        let settings = self.settings().await?;
        let staff = admitted.principal().staff_id();
        let (staff, row) = self.handled(tx, staff, request.complaint_id).await?;
        if !settings.root_causes.contains(&request.root_cause) {
            return Err(Fault::invalid("rootCause"));
        }
        let cause = request.root_cause.as_str();
        if tx.run::<SetRootCause>((row.id, cause)).await? == 0 {
            return Err(changed());
        }
        let by = staff.to_string();
        tx.run::<AddStep>((row.id, "root_cause_recorded", &by, Some(cause)))
            .await?;
        let complaint = self.view_of_case(tx, row.id).await?;
        let answer = RecordRootCauseResponse { complaint };
        once.keep_about(&self.keys, tx, row.id, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn list_cases_now(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListCases>,
        request: ListCasesRequest,
    ) -> Result<ListCasesResponse, Fault> {
        let staff = admitted.principal().staff_id();
        let staff = staff.ok_or_else(Fault::not_found)?;
        let state = request.state.as_ref().map(Code::as_str);
        let state = state
            .map(|s| STATES.into_iter().find(|k| *k == s))
            .map(|s| s.ok_or(Fault::invalid("state")))
            .transpose()?;
        let level = request.level.map(i32::try_from).transpose();
        let level = level.map_err(|_| Fault::invalid("level"))?;
        let team = request.team.as_ref().map(|t| t.as_str().to_owned());
        let before = request.due_before.map(At);
        let after = request.page_token.as_ref().map(row_of_token).transpose()?;
        let mut rows = ctx
            .read_boxed(|rx| {
                let team = team.clone();
                Box::pin(async move {
                    let params = (state, level, team.as_deref(), before, after);
                    Ok::<_, Fault>(rx.all::<ListCaseRows>(params).await?)
                })
            })
            .await?;
        let more = rows.len() > PAGE;
        rows.truncate(PAGE);
        let next = rows.last().filter(|_| more);
        let next_page_token = next.map(|r| token_of_row(r.0)).transpose()?;
        let mut cases = Vec::new();
        for (
            id,
            number,
            state,
            level,
            due,
            team,
            party,
            about_staff,
            about_team,
            by,
            what,
            other,
        ) in rows
        {
            let hidden = self
                .is_excluded(staff, about_staff.as_deref(), about_team.as_deref())
                .await?;
            // A case of the own or a related party is not shown.
            let mut concerned = self.not_conflicted(staff, party).await.is_err();
            if let Some(other) = other {
                concerned |= self.not_conflicted(staff, other).await.is_err();
            }
            if hidden || concerned {
                continue;
            }
            let damaged = || Fault::Damaged("case");
            let (kind, case_id) = case_ref(&what, id)?;
            cases.push(SupportCase {
                kind,
                case_id,
                number: number_of(&number)?,
                state: Code::parse(&state).map_err(|_| damaged())?,
                due_at: due.0,
                level: u32::try_from(level).map_err(|_| damaged())?,
                team: team
                    .map(|t| Code::parse(&t))
                    .transpose()
                    .map_err(|_| damaged())?,
                opened_by: opener(by.as_deref())?,
            });
        }
        Ok(ListCasesResponse {
            cases,
            next_page_token,
        })
    }
}

/// What a row of a list of cases is about.
pub(crate) fn case_ref(what: &str, id: RowId) -> Result<(SupportCaseKind, EntityRef), Fault> {
    if what == "dispute" {
        let id = DisputeId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("dispute"))?;
        Ok((SupportCaseKind::Dispute, subject(id)?))
    } else {
        Ok((SupportCaseKind::Complaint, entity(complaint_id(id)?)?))
    }
}

/// The user of a company who opened a case.
pub(crate) fn opener(by: Option<&str>) -> Result<Option<EntityRef>, Fault> {
    by.map(|b| EntityRef::parse(b).map_err(|_| Fault::Damaged("opener")))
        .transpose()
}

/// The page token of a row.
pub(crate) fn token_of_row(row: RowId) -> Result<Token, Fault> {
    let text = format!("{:032x}", u128::from_be_bytes(*row.as_bytes()));
    Token::parse(&text).map_err(|_| Fault::Damaged("token"))
}
