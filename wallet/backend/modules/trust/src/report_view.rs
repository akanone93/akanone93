// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reading reports. A person sees only the own ones; the receiver of a reported payment is
//! told of no report at all.

use kit_contract::{Admitted, Caller, Code, EntityRef, Principal, Token};
use kit_db::{At, Context, RowId};
use kit_ids::{FraudReportId, MovementId, PartyId, StaffId};

use crate::fault::Fault;
use crate::module::{TrustModule, party_of, row};
use crate::ports::Ports;
use crate::queries::{
    JoinedReports, PartyReports, ReportCases, ReportFacts, ReportKept, ReportPayments, ReportRow,
    ReportRows, ReportSteps,
};
use crate::view::coded;
use crate::{
    GetReportRequest, GetReportResponse, ListReportsRequest, ListReportsResponse, TrustReport,
    TrustReportKind, TrustReportResult, TrustReportState, TrustReportStep, TrustReportStepState,
    op,
};

const PAGE: usize = 20;
const MOST_STEPS: usize = 100;

pub(crate) type StepRow = (
    RowId,
    i32,
    String,
    RowId,
    String,
    Option<String>,
    Option<String>,
    At,
);

/// The columns of `queries/report_kept.sql`.
pub(crate) type KeptRow = (
    RowId,
    RowId,
    String,
    RowId,
    String,
    String,
    Option<RowId>,
    RowId,
    RowId,
);

/// Some reports with all that hangs on them.
#[derive(Default)]
pub(crate) struct Loaded {
    pub(crate) rows: Vec<ReportRow>,
    pub(crate) payments: Vec<(RowId, RowId, Option<RowId>, i64, String)>,
    pub(crate) steps: Vec<StepRow>,
    pub(crate) facts: Vec<(RowId, RowId, String, Vec<u8>)>,
    pub(crate) joined: Vec<(RowId, RowId)>,
    /// The cases that were decided before, oldest first.
    pub(crate) cases: Vec<(RowId, RowId)>,
    pub(crate) kept: Vec<KeptRow>,
}

pub(crate) fn report_id(id: RowId) -> Result<FraudReportId, Fault> {
    FraudReportId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("report"))
}

pub(crate) fn movement_id(id: RowId) -> Result<MovementId, Fault> {
    MovementId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("movement"))
}

impl Loaded {
    pub(crate) fn movements(&self, report: RowId) -> Result<Vec<MovementId>, Fault> {
        let own = self.payments.iter().filter(|p| p.0 == report);
        own.map(|p| movement_id(p.1)).collect()
    }

    /// The report as its owner sees it: nothing of what was written and nothing of others.
    pub(crate) fn view(&self, found: &ReportRow) -> Result<TrustReport, Fault> {
        let (id, number, party, kind, state, result, _, _, created, decide_by, _) = found;
        let result = result.as_deref();
        let result = result.map(|w| coded(TrustReportResult::ALL, TrustReportResult::code, w));
        let mut steps: Vec<&StepRow> = self.steps.iter().filter(|s| s.0 == *id).collect();
        // What is still to be done is never left out.
        steps.sort_by_key(|s| s.4 != "repeating");
        steps.truncate(MOST_STEPS);
        Ok(TrustReport {
            report_id: report_id(*id)?,
            number: Token::parse(&format!("F-{number}")).map_err(|_| Fault::Damaged("number"))?,
            party_id: party_of(*party)?,
            kind: coded(TrustReportKind::ALL, TrustReportKind::code, kind)?,
            movement_ids: self.movements(*id)?,
            state: coded(TrustReportState::ALL, TrustReportState::code, state)?,
            result: result.transpose()?,
            created_at: created.0,
            decide_by: decide_by.0,
            steps: steps.into_iter().map(step_view).collect::<Result<_, _>>()?,
        })
    }
}

fn step_view(found: &StepRow) -> Result<TrustReportStep, Fault> {
    let (_, _, step, target, state, reason, reference, at) = found;
    let code = |word: &str| Code::parse(word).map_err(|_| Fault::Damaged("code"));
    let about_payment = matches!(
        step.as_str(),
        "dispute" | "recall" | "notice" | "payee_block" | "keep" | "release"
    );
    let target_id = match reference {
        Some(text) => Some(EntityRef::parse(text).map_err(|_| Fault::Damaged("reference"))?),
        None if about_payment => {
            let movement = movement_id(*target)?.to_string();
            Some(EntityRef::parse(&movement).map_err(|_| Fault::Damaged("movement"))?)
        }
        None => None,
    };
    Ok(TrustReportStep {
        step: code(step)?,
        target_id,
        state: coded(TrustReportStepState::ALL, TrustReportStepState::code, state)?,
        reason_code: reason.as_deref().map(code).transpose()?,
        at: at.0,
    })
}

impl<P: Ports> TrustModule<P> {
    pub(crate) async fn load(&self, ctx: &mut Context, ids: &[RowId]) -> Result<Loaded, Fault> {
        ctx.read_boxed(|rx| {
            Box::pin(async move {
                Ok::<_, Fault>(Loaded {
                    rows: rx.all::<ReportRows>((ids,)).await?,
                    payments: rx.all::<ReportPayments>((ids,)).await?,
                    steps: rx.all::<ReportSteps>((ids,)).await?,
                    facts: rx.all::<ReportFacts>((ids,)).await?,
                    joined: rx.all::<JoinedReports>((ids,)).await?,
                    cases: rx.all::<ReportCases>((ids,)).await?,
                    kept: rx.all::<ReportKept>((ids,)).await?,
                })
            })
        })
        .await
    }

    /// One report as it now is.
    pub(crate) async fn report_now(
        &self,
        ctx: &mut Context,
        id: RowId,
    ) -> Result<TrustReport, Fault> {
        let loaded = self.load(ctx, &[id]).await?;
        let found = loaded.rows.first().ok_or_else(Fault::not_found)?;
        loaded.view(found)
    }

    /// Whether the caller may see and change what belongs to this party; else as if there
    /// were nothing. Staff need the yes of the register that neither the party nor a receiver
    /// is themselves or a relative: a receiver must not learn who reported.
    pub(crate) async fn may_see(
        &self,
        principal: &Principal,
        party: PartyId,
        payees: &[PartyId],
    ) -> Result<(), Fault> {
        if principal.caller() == Caller::Staff {
            let staff = principal.staff_id().ok_or_else(Fault::not_found)?;
            return self.not_related(staff, party, payees).await;
        }
        let whose = self.whose(principal, Some(party)).await;
        whose.map(drop).map_err(|_| Fault::not_found())
    }

    pub(crate) async fn not_related(
        &self,
        staff: StaffId,
        party: PartyId,
        payees: &[PartyId],
    ) -> Result<(), Fault> {
        for whom in core::iter::once(&party).chain(payees) {
            match self.ask(self.ports.staff_related(staff, *whom)).await {
                Some(false) => {}
                Some(true) => return Err(Fault::not_found()),
                None => return Err(Fault::unanswered()),
            }
        }
        Ok(())
    }

    /// A report that the caller may see, with all that hangs on it.
    pub(crate) async fn own_report(
        &self,
        ctx: &mut Context,
        principal: &Principal,
        id: FraudReportId,
    ) -> Result<Loaded, Fault> {
        let loaded = self.load(ctx, &[row(id.to_bytes())]).await?;
        let found = loaded.rows.first().ok_or_else(Fault::not_found)?;
        let party = party_of(found.2)?;
        let payees = loaded.payments.iter().filter_map(|p| p.2);
        let payees: Vec<PartyId> = payees.map(party_of).collect::<Result<_, _>>()?;
        self.may_see(principal, party, &payees).await?;
        Ok(loaded)
    }

    pub(crate) async fn one_report(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetReport>,
        request: GetReportRequest,
    ) -> Result<GetReportResponse, Fault> {
        let loaded = self
            .own_report(ctx, admitted.principal(), request.report_id)
            .await?;
        let found = loaded.rows.first().ok_or_else(Fault::not_found)?;
        Ok(GetReportResponse {
            report: loaded.view(found)?,
        })
    }

    pub(crate) async fn reports_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListReports>,
        request: ListReportsRequest,
    ) -> Result<ListReportsResponse, Fault> {
        let principal = admitted.principal();
        let (party, _) = self.whose(principal, request.party_id).await?;
        let below = match &request.page_token {
            Some(token) => token
                .as_str()
                .parse()
                .map_err(|_| Fault::invalid("pageToken"))?,
            None => i64::MAX,
        };
        let id = row(party.to_bytes());
        let mut ids: Vec<RowId> = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let ids = rx.all::<PartyReports>((id, below)).await?;
                    Ok::<_, Fault>(ids.into_iter().map(|r| r.0).collect())
                })
            })
            .await?;
        let more = ids.len() > PAGE;
        ids.truncate(PAGE);
        let loaded = self.load(ctx, &ids).await?;
        let next = loaded.rows.last().filter(|_| more).map(|r| r.1);
        let mut reports = Vec::with_capacity(loaded.rows.len());
        for found in &loaded.rows {
            let payees = loaded.payments.iter().filter(|p| p.0 == found.0);
            let payees: Vec<PartyId> = payees
                .filter_map(|p| p.2)
                .map(party_of)
                .collect::<Result<_, _>>()?;
            // Staff are not shown a report that names them or a relative as receiver.
            if principal.caller() == Caller::Staff {
                match self.may_see(principal, party, &payees).await {
                    Ok(()) => {}
                    Err(Fault::General(kit_errors::GeneralError::NotFound)) => continue,
                    Err(fault) => return Err(fault),
                }
            }
            reports.push(loaded.view(found)?);
        }
        let next_page_token = next
            .map(|number| Token::parse(&number.to_string()))
            .transpose()
            .map_err(|_| Fault::Damaged("number"))?;
        Ok(ListReportsResponse {
            reports,
            next_page_token,
        })
    }
}
