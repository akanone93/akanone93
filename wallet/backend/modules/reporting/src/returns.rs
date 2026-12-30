// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The calendar of returns, their checks, preparation and approval (RPT-030 to RPT-032).

use kit_contract::{Admitted, Declared, Hash, Token, UuidText};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::ReportId;
use serde::Deserialize;

use crate::model::{Once, Seen, code, first, instant, row_of, unhex, uuid_of};
use crate::queries as q;
use crate::runs::{RunRow, load};
use crate::suspicious::{self, SUSPICIOUS};
use crate::views::{page, token};
use crate::{
    Alert, ApproveSubmissionRequest, ApproveSubmissionResponse, Fault, GetSubmissionRequest,
    GetSubmissionResponse, ListObligationsRequest, ListObligationsResponse,
    PrepareSubmissionRequest, PrepareSubmissionResponse, ReportChannel, ReportCheck, ReportError,
    ReportEvent, ReportModule, ReportOverdue, ReportSubmission, ReportSubmissionState, op,
};

const PREPARE: &str = "wallet.report.regulatory.prepare";
const APPROVE: &str = "wallet.report.regulatory.approve";

/// A stored obligation, as the query writes it.
#[derive(Deserialize)]
pub(crate) struct SubRow {
    pub(crate) id: String,
    pub(crate) obligation_code: String,
    pub(crate) definition_code: Option<String>,
    pub(crate) due_at: i64,
    pub(crate) state: String,
    pub(crate) report_id: Option<String>,
    pub(crate) sha256: Option<String>,
    pub(crate) preparer: Option<String>,
    pub(crate) approver: Option<String>,
    pub(crate) attempt: i32,
    pub(crate) channel: Option<String>,
    pub(crate) receipt_ref: Option<String>,
    pub(crate) send_ref: Option<String>,
    pub(crate) alerted: bool,
    pub(crate) sending_since: Option<i64>,
    /// Only of a report of suspicion.
    #[serde(default)]
    pub(crate) parties: Vec<String>,
}

impl SubRow {
    pub(crate) fn read(json: &str) -> Result<Self, Fault> {
        serde_json::from_str(json).map_err(|_| Fault::Damaged("submission"))
    }
}

pub(crate) fn missing() -> Fault {
    Fault::General(GeneralError::NotFound)
}

fn submission_state(word: &str) -> Result<ReportSubmissionState, Fault> {
    Ok(match word {
        "open" => ReportSubmissionState::Open,
        "prepared" => ReportSubmissionState::Prepared,
        "approved" => ReportSubmissionState::Approved,
        "sending" => ReportSubmissionState::Sending,
        "submitted" => ReportSubmissionState::Submitted,
        "overdue" => ReportSubmissionState::Overdue,
        _ => return Err(Fault::Damaged("state")),
    })
}

/// The obligation as an answer shows it.
pub(crate) fn shown(sub: &SubRow, checks: Vec<ReportCheck>) -> Result<ReportSubmission, Fault> {
    let report_id = sub.report_id.as_deref().map(|text| {
        let row = row_of(text)?;
        ReportId::from_bytes(*row.as_bytes()).map_err(|_| Fault::Damaged("run id"))
    });
    let channel = sub.channel.as_deref().map(|word| match word {
        "connector" => Ok(ReportChannel::Connector),
        "download" => Ok(ReportChannel::Download),
        _ => Err(Fault::Damaged("channel")),
    });
    Ok(ReportSubmission {
        id: UuidText::parse(&sub.id).map_err(|_| Fault::Damaged("id"))?,
        obligation_code: code(&sub.obligation_code)?,
        due_at: instant(sub.due_at)?,
        state: submission_state(&sub.state)?,
        report_id: report_id.transpose()?,
        sha256: (sub.sha256.as_deref())
            .map(|hash| Hash::parse(hash).map_err(|_| Fault::Damaged("hash")))
            .transpose()?,
        attempt: u32::try_from(sub.attempt).map_err(|_| Fault::Damaged("attempt"))?,
        channel: channel.transpose()?,
        receipt_ref: (sub.receipt_ref.as_deref())
            .map(|text| Token::parse(text).map_err(|_| Fault::Damaged("receipt")))
            .transpose()?,
        checks,
    })
}

/// Locks the obligation until the transaction ends, and reads it.
pub(crate) async fn lock(tx: &mut Tx<'_>, id: RowId) -> Result<SubRow, Fault> {
    if tx.lock::<q::LockSubmission>(&[id]).await?.is_empty() {
        return Err(missing());
    }
    read(tx, id).await
}

pub(crate) async fn read(tx: &mut Tx<'_>, id: RowId) -> Result<SubRow, Fault> {
    let row = tx.optional::<q::GetSubmission>((id,)).await?;
    SubRow::read(&row.ok_or_else(missing)?.0)
}

/// The run that is attached, and whether it is still the file to send: ready and not
/// corrected by a newer run.
pub(crate) async fn attached(tx: &mut Tx<'_>, sub: &SubRow) -> Result<(RunRow, bool), Fault> {
    let id = sub
        .report_id
        .as_deref()
        .ok_or(ReportError::SubmissionState)?;
    let run = load(tx, row_of(id)?).await?.ok_or(Fault::Damaged("run"))?;
    let current = run.state == "ready" && !run.superseded;
    Ok((run, current))
}

impl ReportModule {
    /// Creates each obligation of the calendar once (RPT-030); returns how many were new.
    ///
    /// # Errors
    /// A database error.
    pub async fn obligations(&self, context: &mut Context) -> Result<u64, Fault> {
        let settings = self.settings();
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.CreateObligations"), |tx| {
                let settings = settings.clone();
                Box::pin(async move {
                    let mut added = 0_u64;
                    for entry in &settings.calendar {
                        for due in &entry.due {
                            let row = kit_ids::ReportId::new(self.clock(), self.random());
                            let params = (
                                RowId::new(row.to_bytes()),
                                &*entry.code,
                                due.at.unix_millis(),
                                &*entry.definition_code,
                                due.remind_at.unix_millis(),
                            );
                            let new = tx.run::<q::AddObligation>(params).await?;
                            added = added.saturating_add(new);
                        }
                    }
                    Ok(added)
                })
            })
            .await
    }

    /// Marks what is past its time and publishes `report.overdue` (RPT-035); returns the
    /// codes.
    pub(crate) async fn mark_overdue(&self, tx: &mut Tx<'_>) -> Result<Vec<String>, Fault> {
        let mut codes = Vec::new();
        for (id, name, due) in tx.all::<q::Overdue>((self.now(),)).await? {
            let event = ReportEvent::Overdue(ReportOverdue {
                obligation_code: code(&name)?,
                due_at: instant(due)?,
            });
            kit_events::write(tx, uuid_of(id), &event).await?;
            codes.push(name);
        }
        Ok(codes)
    }

    /// Reminds the owner before the due time and alerts after it (RPT-035).
    ///
    /// # Errors
    /// A database error or a port that does not answer.
    pub async fn watch(&self, context: &mut Context) -> Result<(), Fault> {
        let now = self.now();
        let (late, soon) = context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.Watch"), |tx| {
                Box::pin(async move {
                    let late = self.mark_overdue(tx).await?;
                    let soon = tx.all::<q::Remind>((now,)).await?;
                    Ok((late, soon))
                })
            })
            .await?;
        for name in late {
            self.outside.alerts.raise(Alert::Overdue(name)).await?;
        }
        for (name,) in soon {
            self.outside.alerts.raise(Alert::DueSoon(name)).await?;
        }
        Ok(())
    }

    pub(crate) async fn list_returns<O: Declared>(
        &self,
        context: &mut Context,
        _: &Admitted<O>,
        request: ListObligationsRequest,
    ) -> Result<ListObligationsResponse, Fault> {
        let (size, after) = page(request.page_size, request.page_token.as_ref())?;
        let rows = context
            .read_boxed::<_, Fault, _>(|rx| {
                Box::pin(async move {
                    let limit = i64::from(size).saturating_add(1);
                    Ok(rx.all::<q::ListSubmissions>((after, limit)).await?)
                })
            })
            .await?;
        let size = usize::try_from(size).unwrap_or(usize::MAX);
        let mut subs = Vec::new();
        for (json,) in rows.iter().take(size) {
            subs.push(SubRow::read(json)?);
        }
        let next = subs.last().filter(|_| rows.len() > size);
        let next = next.map(|sub| token(&sub.id)).transpose()?;
        let submissions = subs.iter().map(|sub| shown(sub, Vec::new()));
        Ok(ListObligationsResponse {
            submissions: submissions.collect::<Result<_, _>>()?,
            next_page_token: next,
            as_of: instant(self.now())?,
        })
    }

    pub(crate) async fn get_return(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::GetSubmission>,
        request: GetSubmissionRequest,
    ) -> Result<GetSubmissionResponse, Fault> {
        let signed = admitted.evidence().signed().ok_or_else(missing)?;
        let returns = signed.holds(PREPARE) || signed.holds(APPROVE);
        // Only for the group is the table of reports of suspicion read (RPT-041).
        let group = signed.holds(SUSPICIOUS).then(|| signed.staff());
        if !returns && group.is_none() {
            return Err(missing());
        }
        let id = row_of(request.submission_id.as_str())?;
        // The checks read the lines of the run; nothing is changed.
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.GetSubmission"), |tx| {
                Box::pin(async move {
                    if let Some(staff) = group
                        && let Some(sar) = suspicious::read(tx, id).await?
                    {
                        self.apart(staff, &sar.parties).await?;
                        let submission = shown(&sar, Vec::new())?;
                        return Ok(GetSubmissionResponse { submission });
                    }
                    if !returns {
                        return Err(missing());
                    }
                    let sub = read(tx, id).await?;
                    let checks = if sub.report_id.is_some() {
                        let (run, _) = attached(tx, &sub).await?;
                        let rules = run.spec()?.checks;
                        self.evaluate(tx, row_of(&run.id)?, &rules).await?
                    } else {
                        Vec::new()
                    };
                    Ok(GetSubmissionResponse {
                        submission: shown(&sub, checks)?,
                    })
                })
            })
            .await
    }

    pub(crate) async fn prepare(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PrepareSubmission>,
        request: PrepareSubmissionRequest,
    ) -> Result<PrepareSubmissionResponse, Fault> {
        let once = Once::of(admitted, &request, 0)?;
        if let Seen::Before(answer) = once.take(tx).await? {
            return first(answer);
        }
        let person = self.person(admitted).await?;
        let id = row_of(request.submission_id.as_str())?;
        let sub = lock(tx, id).await?;
        let run_id = RowId::new(request.report_id.to_bytes());
        let run = load(tx, run_id).await?.ok_or_else(missing)?;
        let spec = run.spec()?;
        if spec.kind == "suspicious" {
            return Err(missing());
        }
        // A return is the whole report, never one that was filtered.
        let filtered = spec.category.is_some() || spec.party_id.is_some();
        if filtered || sub.definition_code.as_deref() != Some(&*spec.definition_code) {
            return Err(ReportError::SubmissionState.into());
        }
        let failed_rule = (run.reason_code.as_deref()).is_some_and(|r| r.contains("_line_"));
        if run.state == "blocked" && failed_rule {
            return Err(ReportError::CheckRuleFailed.into());
        }
        let past = run.expires_at.is_some_and(|expires| expires <= self.now());
        if run.state != "ready" || run.superseded || past {
            return Err(ReportError::SubmissionState.into());
        }
        let hash = unhex(run.sha256.as_deref().ok_or(Fault::Damaged("hash"))?)?;
        let preparer = person.staff().to_string();
        if tx
            .run::<q::Prepare>((id, run_id, &hash, &*preparer))
            .await?
            != 1
        {
            return Err(ReportError::SubmissionState.into());
        }
        let answer = PrepareSubmissionResponse {
            submission: shown(&read(tx, id).await?, Vec::new())?,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn approve(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ApproveSubmission>,
        request: ApproveSubmissionRequest,
    ) -> Result<ApproveSubmissionResponse, Fault> {
        let once = Once::of(admitted, &request, 0)?;
        if let Seen::Before(answer) = once.take(tx).await? {
            return first(answer);
        }
        let signed = admitted.evidence().signed();
        let signed = signed.ok_or(GeneralError::NotAllowed)?;
        let id = row_of(request.submission_id.as_str())?;
        let approvers = [Some(signed.staff()), signed.second()];
        let sub = if tx.lock::<q::LockSubmission>(&[id]).await?.is_empty() {
            self.approve_sar(tx, approvers, id, &request).await?
        } else {
            self.approve_return(tx, approvers, id, &request).await?
        };
        let answer = ApproveSubmissionResponse {
            submission: shown(&sub, Vec::new())?,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    /// The approval of a return that the transaction holds locked.
    async fn approve_return(
        &self,
        tx: &mut Tx<'_>,
        approvers: [Option<kit_ids::StaffId>; 2],
        id: RowId,
        request: &ApproveSubmissionRequest,
    ) -> Result<SubRow, Fault> {
        let sub = read(tx, id).await?;
        let waiting = matches!(&*sub.state, "prepared" | "overdue") && sub.approver.is_none();
        if !waiting || sub.sha256.as_deref() != Some(request.sha256.as_str()) {
            return Err(ReportError::SubmissionState.into());
        }
        let (run, current) = attached(tx, &sub).await?;
        if !current {
            return Err(ReportError::SubmissionState.into());
        }
        // Neither of the two who approve may be the preparer (RPT-032).
        let made = |staff: &kit_ids::StaffId| sub.preparer == Some(staff.to_string());
        if approvers.iter().flatten().any(made) {
            return Err(ReportError::ReportNotPermitted.into());
        }
        let rules = run.spec()?.checks;
        let checks = self.evaluate(tx, row_of(&run.id)?, &rules).await?;
        if !checks.iter().all(|check| check.passed) {
            return Err(ReportError::CheckRuleFailed.into());
        }
        let approver = approvers[0].ok_or(GeneralError::NotAllowed)?.to_string();
        if tx.run::<q::Approve>((id, &*approver)).await? != 1 {
            return Err(ReportError::SubmissionState.into());
        }
        read(tx, id).await
    }
}
