// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reports of suspicion (RPT-040 to RPT-042). Only the authorised group reaches one, and a
//! member whom it concerns does not. For everybody else it does not exist: they get the
//! answer of an unknown ID, and the table of these reports is not read for them. No event,
//! list, log or file in the store shows one.

use kit_contract::{Admitted, EntityRef, Token};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, ReportId, StaffId};
use serde_json::json;

use crate::model::{Once, Seen, code, date, first, hex, instant, reveal, row_of, sha256};
use crate::queries as q;
use crate::returns::{SubRow, missing};
use crate::submit::Leaving;
use crate::{
    Alert, ApproveSubmissionRequest, Fault, PrepareSuspiciousReportRequest,
    PrepareSuspiciousReportResponse, ReportChannel, ReportError, ReportModule, ReportRun,
    ReportState, SubmitReportRequest, Suspicion, op,
};

/// The permission of the authorised group.
pub(crate) const SUSPICIOUS: &str = "wallet.report.suspicious";
const DEFINITION: &str = "suspicious_activity";
/// The most movements of one report.
const MOST_MOVEMENTS: usize = 10_000;

/// A report of suspicion as the query writes it; none for any other ID.
pub(crate) async fn read(tx: &mut Tx<'_>, id: RowId) -> Result<Option<SubRow>, Fault> {
    let row = tx.optional::<q::GetSar>((id,)).await?;
    row.map(|(json,)| SubRow::read(&json)).transpose()
}

impl ReportModule {
    /// Refuses, as for an unknown ID, a person who is one of the parties or related to one
    /// (`RSK-092`).
    pub(crate) async fn apart(&self, staff: StaffId, parties: &[String]) -> Result<(), Fault> {
        let parties: Vec<PartyId> = (parties.iter())
            .map(|party| PartyId::parse(party).map_err(|_| Fault::Damaged("party")))
            .collect::<Result<_, _>>()?;
        if self.outside.staff.concerns(staff, &parties).await? {
            return Err(missing());
        }
        Ok(())
    }

    /// Whether the person holds the right of the group now, for operations whose declared
    /// permission does not prove it.
    async fn member(&self, staff: StaffId) -> Result<(), Fault> {
        if !self.outside.staff.holds(staff, SUSPICIOUS).await? {
            return Err(missing());
        }
        Ok(())
    }

    pub(crate) async fn prepare_suspicious(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::PrepareSuspiciousReport>,
        request: PrepareSuspiciousReportRequest,
    ) -> Result<PrepareSuspiciousReportResponse, Fault> {
        let signed = admitted.evidence().signed();
        let signed = signed.filter(|s| s.holds(SUSPICIOUS)).ok_or_else(missing)?;
        let once = Once::of(admitted, &request, 0)?;
        if let Seen::Before(answer) = once.take(tx).await? {
            return first(answer);
        }
        let staff = signed.staff();
        let reason = signed.reason().ok_or(GeneralError::ApprovalRequired)?;
        let case_id = request.case_id.to_string();
        let case = self.outside.cases.suspicion(&case_id).await?;
        let case = case.ok_or_else(missing)?;
        let parties: Vec<String> = case.party_ids.iter().map(ToString::to_string).collect();
        self.apart(staff, &parties).await?;
        if parties.is_empty() || parties.len() > 100 || case.movement_ids.len() > MOST_MOVEMENTS {
            return Err(ReportError::SubmissionState.into());
        }
        let id = ReportId::new(self.clock(), self.random());
        let reason = (self.outside.key).seal(&id.to_bytes(), reveal(reason).as_bytes())?;
        self.store_sar(tx, id, &case_id, &case, (staff, reason))
            .await?;
        let today = instant(self.now())?.to_string();
        let today = date(today.get(..10).ok_or(Fault::Damaged("date"))?)?;
        let requested_by = EntityRef::parse(&staff.to_string());
        let answer = PrepareSuspiciousReportResponse {
            report: ReportRun {
                id,
                definition_code: code(DEFINITION)?,
                definition_version: 1,
                state: ReportState::Ready,
                period_from: today,
                period_to: today,
                requested_by: requested_by.map_err(|_| Fault::Damaged("requester"))?,
                data_as_of: None,
                data_age_seconds: 0,
                totals: Vec::new(),
                sha256: None,
                rows: 0,
                expires_at: None,
                supersedes: None,
                changed_lines: 0,
                reason_code: None,
            },
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    /// Takes the next number of the year and stores the sealed file, both or neither.
    async fn store_sar(
        &self,
        tx: &mut Tx<'_>,
        id: ReportId,
        case_id: &str,
        case: &Suspicion,
        by: (StaffId, Vec<u8>),
    ) -> Result<(), Fault> {
        let now = self.now();
        let year = instant(now)?.to_string();
        let year: i32 =
            (year.get(..4).and_then(|year| year.parse().ok())).ok_or(Fault::Damaged("year"))?;
        let taken = tx.optional::<q::TakeNumber>((year,)).await?;
        let (counter,) = taken.ok_or(Fault::Damaged("number"))?;
        let number = format!("STR-{year}-{counter:06}");
        let parties: Vec<String> = case.party_ids.iter().map(ToString::to_string).collect();
        let file = json!({
            "schema": "plux.str.v1",
            "number": number,
            "case_id": case_id,
            "party_ids": parties,
            "movement_ids": case.movement_ids,
            "grounds": case.grounds,
            "reasoning": reveal(&case.reasoning),
        })
        .to_string();
        let sha = sha256(file.as_bytes());
        let row = RowId::new(id.to_bytes());
        let content = self.outside.key.seal(row.as_bytes(), file.as_bytes())?;
        let preparer = by.0.to_string();
        let params = (
            row,
            case_id,
            year,
            counter,
            &*number,
            &parties,
            case.due_at.unix_millis(),
            &content,
            &sha,
            &*preparer,
            &by.1,
            now,
        );
        // A case has one report; a refusal gives the number back.
        if tx.run::<q::InsertSar>(params).await? != 1 {
            return Err(ReportError::SubmissionState.into());
        }
        Ok(())
    }

    /// The approval of one file hash by two members of the group, neither of them the
    /// preparer (RPT-032).
    pub(crate) async fn approve_sar(
        &self,
        tx: &mut Tx<'_>,
        approvers: [Option<StaffId>; 2],
        id: RowId,
        request: &ApproveSubmissionRequest,
    ) -> Result<SubRow, Fault> {
        for staff in approvers.iter().flatten() {
            self.member(*staff).await?;
        }
        if tx.lock::<q::LockSar>(&[id]).await?.is_empty() {
            return Err(missing());
        }
        let sar = read(tx, id).await?.ok_or_else(missing)?;
        for staff in approvers.iter().flatten() {
            self.apart(*staff, &sar.parties).await?;
        }
        if sar.state != "prepared" || sar.sha256.as_deref() != Some(request.sha256.as_str()) {
            return Err(ReportError::SubmissionState.into());
        }
        let made = |staff: &StaffId| sar.preparer == Some(staff.to_string());
        if approvers.iter().flatten().any(made) {
            return Err(ReportError::ReportNotPermitted.into());
        }
        let approver = approvers[0].ok_or(GeneralError::NotAllowed)?.to_string();
        if tx.run::<q::ApproveSar>((id, &*approver)).await? != 1 {
            return Err(ReportError::SubmissionState.into());
        }
        read(tx, id).await?.ok_or_else(missing)
    }

    /// Checks that the approved file may leave and marks it. It leaves by the connector
    /// only: no operation hands such a file to a person.
    pub(crate) async fn mark_sar(
        &self,
        tx: &mut Tx<'_>,
        sender: StaffId,
        repeated: bool,
        id: RowId,
        request: &SubmitReportRequest,
    ) -> Result<Option<Leaving>, Fault> {
        self.member(sender).await?;
        if tx.lock::<q::LockSar>(&[id]).await?.is_empty() {
            return Err(missing());
        }
        let sar = read(tx, id).await?.ok_or_else(missing)?;
        self.apart(sender, &sar.parties).await?;
        let gone = sar.state == "submitted" || sar.sending_since.is_some();
        if gone && repeated {
            return Ok(None);
        }
        let handed = request.hand_over_reference.as_ref().map(Token::as_str);
        if gone
            || sar.state != "approved"
            || sar.sha256.as_deref() != Some(request.sha256.as_str())
            || request.channel != ReportChannel::Connector
            || handed.is_some()
        {
            return Err(ReportError::SubmissionState.into());
        }
        self.start_sar(tx, id, &sar).await
    }

    async fn start_sar(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
        sar: &SubRow,
    ) -> Result<Option<Leaving>, Fault> {
        let hash = sar.sha256.clone().ok_or(Fault::Damaged("hash"))?;
        let reference = sar.send_ref.clone().unwrap_or_else(|| {
            let start = hex(id.as_bytes());
            format!("{start}.{}", hash.get(..32).unwrap_or_default())
        });
        if sar.sending_since.is_none() {
            let params = (id, self.now(), &*reference);
            if tx.run::<q::StartSar>(params).await? != 1 {
                return Err(ReportError::SubmissionState.into());
            }
        }
        let content = tx.optional::<q::SarContent>((id,)).await?;
        let (content,) = content.ok_or(Fault::Damaged("content"))?;
        Ok(Some(Leaving::sealed(
            reference,
            DEFINITION,
            hash,
            (id, content),
        )))
    }

    pub(crate) async fn receive_sar(
        &self,
        context: &mut Context,
        id: RowId,
        receipt: String,
    ) -> Result<(), Fault> {
        let now = self.now();
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.StoreReceipt"), |tx| {
                let receipt = receipt.clone();
                Box::pin(async move {
                    tx.run::<q::ReceiveSar>((id, &*receipt, now)).await?;
                    Ok(())
                })
            })
            .await
    }

    pub(crate) async fn take_back_sar(
        &self,
        context: &mut Context,
        id: RowId,
    ) -> Result<(), Fault> {
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.NotSent"), |tx| {
                Box::pin(async move {
                    tx.run::<q::SarNotSent>((id,)).await?;
                    Ok(())
                })
            })
            .await
    }

    /// Repeats every approved report without a receipt under its reference; the group is
    /// alerted after `report.sendAlertAfter`. Returns how many are still without one.
    pub(crate) async fn resend_sars(&self, context: &mut Context) -> Result<usize, Fault> {
        let (mut without, mut after) = (0_usize, None);
        loop {
            let rows = context
                .read_boxed::<_, Fault, _>(|rx| {
                    Box::pin(async move { Ok(rx.all::<q::UnsentSar>((after,)).await?) })
                })
                .await?;
            for (json,) in &rows {
                let sar = SubRow::read(json)?;
                let id = row_of(&sar.id)?;
                after = Some(id);
                if !self.send_sar_again(context, id).await? {
                    without = without.saturating_add(1);
                    self.alert_group(context, id, &sar).await?;
                }
            }
            if rows.len() < 100 {
                return Ok(without);
            }
        }
    }

    async fn send_sar_again(&self, context: &mut Context, id: RowId) -> Result<bool, Fault> {
        let next = context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.Resend"), |tx| {
                Box::pin(async move {
                    tx.lock::<q::LockSar>(&[id]).await?;
                    let sar = read(tx, id).await?.ok_or_else(missing)?;
                    if sar.state == "submitted" {
                        return Ok(None);
                    }
                    self.start_sar(tx, id, &sar).await
                })
            })
            .await?;
        let Some(leaving) = next else {
            return Ok(true);
        };
        let boundary = Boundary::new("report.SendSarAgain", "send", Moment::BeforeSending);
        self.boundaries.step_boundary(boundary);
        if let crate::Sent::Receipt(receipt) = self.send(context, &leaving).await {
            self.receive_sar(context, id, receipt).await?;
            return Ok(true);
        }
        Ok(false)
    }

    async fn alert_group(
        &self,
        context: &mut Context,
        id: RowId,
        sar: &SubRow,
    ) -> Result<(), Fault> {
        let limit = self.alert_after_millis();
        let since = sar.sending_since.unwrap_or(sar.due_at);
        if sar.alerted || self.now().saturating_sub(since) < limit {
            return Ok(());
        }
        self.outside.alerts.raise(Alert::GroupNoReceipt).await?;
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.Resend"), |tx| {
                Box::pin(async move {
                    tx.run::<q::SarAlerted>((id,)).await?;
                    Ok(())
                })
            })
            .await
    }

    /// Tells `risk` which report it was given to, until `risk` has taken that (`RSK-083`).
    pub(crate) async fn tell_cases(&self, context: &mut Context) -> Result<(), Fault> {
        let rows = context
            .read_boxed::<_, Fault, _>(|rx| {
                Box::pin(async move { Ok(rx.all::<q::UntoldSar>(()).await?) })
            })
            .await?;
        for (id, case_id) in rows {
            let report = ReportId::from_bytes(*id.as_bytes());
            let report = report.map_err(|_| Fault::Damaged("run id"))?;
            self.outside.cases.taken(&case_id, report).await?;
            context
                .transaction_boxed::<_, Fault, _>(Cause::operation("report.Resend"), |tx| {
                    Box::pin(async move {
                        tx.run::<q::SarTold>((id,)).await?;
                        Ok(())
                    })
                })
                .await?;
        }
        Ok(())
    }
}
