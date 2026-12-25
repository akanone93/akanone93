// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reports of suspicion (`RSK-083`) and the restriction a suspicion may ask for (`RSK-086`).

use kit_contract::{Admitted, Token, UuidText};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{CaseId, MovementId, PartyId, PrivateTextId, ReportId};

use crate::cases::{self, Case, Derived, New, conflict, staff};
use crate::fault::Fault;
use crate::once::{Once, row, uuid};
use crate::queries::{
    AssignNew, Follows, PrepareReport, ReportTold, ReportView, Reports, ReportsLate, RestrictDone,
    RestrictDue, SetReport,
};
use crate::{
    ApproveSuspicionReportRequest, ApproveSuspicionReportResponse, GetSuspicionReportRequest,
    GetSuspicionReportResponse, ListSuspicionReportsRequest, ListSuspicionReportsResponse,
    RiskError, RiskModule, RiskSuspicionReport, RiskSuspicionState, op,
};

type ReportRow = (
    RowId,
    RowId,
    Vec<String>,
    Vec<String>,
    Vec<String>,
    String,
    At,
    String,
    Option<String>,
    String,
);

fn shown(row: &ReportRow) -> Result<RiskSuspicionReport, Fault> {
    let parties = row.2.iter().filter(|p| p.starts_with("pty_"));
    Ok(RiskSuspicionReport {
        report_id: UuidText::parse(&uuid(row.0)).map_err(|_| Fault::Damaged)?,
        case_id: cases::case_id(row.1)?,
        party_ids: parties
            .map(|p| PartyId::parse(p))
            .collect::<Result<_, _>>()
            .map_err(|_| Fault::Damaged)?,
        movement_ids: row
            .3
            .iter()
            .map(|m| MovementId::parse(m))
            .collect::<Result<_, _>>()
            .map_err(|_| Fault::Damaged)?,
        grounds: row
            .4
            .iter()
            .map(|g| kit_contract::Code::parse(g))
            .collect::<Result<_, _>>()
            .map_err(|_| Fault::Damaged)?,
        note_ref: PrivateTextId::parse(&row.5).map_err(|_| Fault::Damaged)?,
        due_at: row.6.0,
        state: RiskSuspicionState::of(&row.7).ok_or(Fault::Damaged)?,
        reporting_id: row
            .8
            .as_deref()
            .map(ReportId::parse)
            .transpose()
            .map_err(|_| Fault::Damaged)?,
    })
}

/// Prepares the report of a decided suspicion, in the transaction of the decision.
pub(crate) async fn prepare(
    tx: &mut Tx<'_>,
    case: &Case,
    deadline: Option<u32>,
) -> Result<(), Fault> {
    let id = CaseId::derived("report", &uuid(case.id))?;
    let note = case.note.as_deref().ok_or(Fault::Damaged)?;
    let by = case.proposed_by.as_deref().ok_or(Fault::Damaged)?;
    let due = i64::from(deadline.unwrap_or(0));
    let params = (RowId::new(id.to_bytes()), case.id, note, by, due);
    tx.run::<PrepareReport>(params).await?;
    Ok(())
}

impl RiskModule {
    pub(crate) async fn approve_report(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ApproveSuspicionReport>,
        request: ApproveSuspicionReportRequest,
    ) -> Result<ApproveSuspicionReportResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let id = row(request.report_id.as_str()).ok_or(Fault::invalid("report_id"))?;
        let (person, second) = staff(admitted)?;
        let key = [format!("report:{}", uuid(id))];
        tx.optional::<crate::queries::LockSubjects>((&key,)).await?;
        let found = tx.optional::<ReportView>((id, &person)).await?;
        let found = found.ok_or(Fault::General(GeneralError::NotFound))?;
        if found.7 != "prepared" {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        let preparer = found.9.clone();
        let persons: Vec<String> = [Some(person.clone()), second]
            .into_iter()
            .flatten()
            .collect();
        let (own, related) = conflict(tx, &persons, &found.2).await?;
        if own || related || preparer == person {
            return Err(Fault::Own(RiskError::ConflictOfInterest));
        }
        let state = if request.agree { "approved" } else { "dropped" };
        let approver = request.agree.then_some(&*person);
        tx.run::<SetReport>((id, state, approver)).await?;
        if !request.agree {
            self.again(tx, id, found.1, &preparer).await?;
        }
        let response = ApproveSuspicionReportResponse {
            state: RiskSuspicionState::of(state).ok_or(Fault::Damaged)?,
        };
        once.keep(tx, &response).await?;
        Ok(response)
    }

    /// A report that was not agreed: the decided case stays, and a new one that follows it
    /// is assigned to the person who prepared it (`RSK-097`).
    async fn again(
        &self,
        tx: &mut Tx<'_>,
        report: RowId,
        old: RowId,
        preparer: &str,
    ) -> Result<(), Fault> {
        let case = cases::lock_row(tx, old).await?.ok_or(Fault::Damaged)?;
        let id = CaseId::derived("again", &uuid(report))?;
        let settings = self.ports.settings();
        let new = New {
            id: RowId::new(id.to_bytes()),
            kind: "aml",
            // The case of a match is about a screening; the new one is about its party.
            subject: case.party.as_deref().unwrap_or(&case.subject),
            party: case.party.as_deref(),
            parties: &case.parties,
            seconds: settings.cases.deadline("aml"),
        };
        let new = cases::open(tx, &settings, new).await?;
        let new = RowId::new(new.to_bytes());
        tx.run::<AssignNew>((new, preparer)).await?;
        tx.run::<Follows>((new, old)).await?;
        Ok(())
    }

    /// `risk.GetSuspicionReport`, for staff only. No module reads or takes over a report:
    /// which caller may is not decided.
    pub(crate) async fn suspicion_report(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::GetSuspicionReport>,
        request: GetSuspicionReportRequest,
    ) -> Result<GetSuspicionReportResponse, Fault> {
        let (person, _) = staff(admitted)?;
        if request.reporting_id.is_some() {
            return Err(Fault::invalid("reporting_id"));
        }
        let id = row(request.report_id.as_str()).ok_or(Fault::invalid("report_id"))?;
        let found = tx.optional::<ReportView>((id, &person)).await?;
        let found = found.ok_or(Fault::General(GeneralError::NotFound))?;
        Ok(GetSuspicionReportResponse {
            report: shown(&found)?,
        })
    }

    pub(crate) async fn suspicion_reports(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListSuspicionReports>,
        request: ListSuspicionReportsRequest,
    ) -> Result<ListSuspicionReportsResponse, Fault> {
        let (person, _) = staff(admitted)?;
        let size = self.ports.settings().page(request.page_size);
        let after = request
            .page_token
            .as_ref()
            .map(|t| row(t.as_str()).ok_or(Fault::invalid("page_token")));
        let after = after.transpose()?;
        let state = request.state.map(RiskSuspicionState::code);
        let person = &*person;
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    rx.all::<Reports>((person, state, after, size))
                        .await
                        .map_err(Fault::from)
                })
            })
            .await?;
        let full = i64::try_from(rows.len()).is_ok_and(|n| n == size);
        let next = rows.last().filter(|_| full).map(|r| uuid(r.0));
        Ok(ListSuspicionReportsResponse {
            reports: rows.iter().map(shown).collect::<Result<_, _>>()?,
            next_page_token: next
                .map(|n| Token::parse(&n))
                .transpose()
                .map_err(|_| Fault::Damaged)?,
            as_of: self.clock.now(),
        })
    }

    /// Alerts the authorised group about reports that wait, and restricts the parties of
    /// suspicions that ask for it; both are repeated until done.
    pub(crate) async fn follow_suspicions(&self, ctx: &mut Context) -> Result<(), Fault> {
        let most = i64::from(self.ports.settings().upkeep_batch);
        let (late, restrict) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let late = rx.all::<ReportsLate>((most,)).await?;
                    let restrict = rx.all::<RestrictDue>((most,)).await?;
                    Ok::<_, Fault>((late, restrict))
                })
            })
            .await?;
        for (id, high) in late {
            if !self.ports.tell_authorised(&uuid(id), high).await {
                continue;
            }
            self.boundaries.step_boundary(Boundary::new(
                "risk.report",
                "follow_suspicions 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("risk.TellAuthorised"), |tx| {
                Box::pin(async move {
                    tx.run::<ReportTold>((id, high)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        for (party,) in restrict {
            if !self.ports.restrict_party(&party).await {
                continue;
            }
            let party = &*party;
            self.boundaries.step_boundary(Boundary::new(
                "risk.report",
                "follow_suspicions 2",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("risk.RestrictParty"), |tx| {
                Box::pin(async move {
                    tx.run::<RestrictDone>((party,)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }
}
