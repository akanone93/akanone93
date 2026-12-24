// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What leaves the module: parts of a file to a person with the right, scheduled reports to
//! their receivers, and the end of a file's time (RPT-025 to RPT-028).

use kit_contract::{Admitted, Code, FileHead, FilePart, Hash, PartContent};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{ReportId, StaffId};

use crate::model::{Once, Seen, invalid, reveal, unhex};
use crate::queries as q;
use crate::rights::{Person, VIEW, class_permission};
use crate::runs::{RunRow, Spec, load};
use crate::seal::{base64, place};
use crate::{
    Alert, DownloadReportRequest, DownloadReportResponse, Fault, ReportError, ReportFormat,
    ReportModule, RequestReportRequest, Scheduled, op,
};

impl ReportModule {
    pub(crate) async fn download(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DownloadReport>,
        request: DownloadReportRequest,
    ) -> Result<DownloadReportResponse, Fault> {
        let person = self.person(admitted).await?;
        // Every part is a call of its own under the key of the whole file.
        let once = Once::of(admitted, &request, request.position)?;
        let new = matches!(once.take(tx).await?, Seen::New);
        let id = RowId::new(request.report_id.to_bytes());
        let run = load(tx, id).await?;
        let run = run.ok_or(Fault::General(GeneralError::NotFound))?;
        let spec = run.spec()?;
        person.may_see(&spec, true)?;
        let past = run.expires_at.is_some_and(|expires| expires <= self.now());
        if run.state == "expired" || past {
            return Err(ReportError::FileExpired.into());
        }
        let (Some(file), Some(parts), "ready") = (&run.file_ref, run.parts, &*run.state) else {
            return Err(GeneralError::NotFound.into());
        };
        let parts = u32::try_from(parts).map_err(|_| Fault::Damaged("parts"))?;
        if request.position >= parts {
            return Err(invalid("position"));
        }
        if spec.personal && new {
            self.limit_export(tx, &person, id, &run, request.position)
                .await?;
        }
        self.record_download(tx, admitted, &person, id, request.position)
            .await?;
        let sealed = self.outside.files.get(file, request.position).await?;
        let plain = self
            .outside
            .key
            .open(&place(file, request.position), &sealed)?;
        let content = PartContent::parse(&base64(&plain));
        Ok(DownloadReportResponse {
            part: FilePart {
                position: request.position,
                content: content.map_err(|_| Fault::Damaged("part"))?,
                head: (request.position == 0)
                    .then(|| head(&run, &spec))
                    .transpose()?,
            },
            parts,
        })
    }

    /// PTY-043: an export of personal data is counted and may be refused. A later part is
    /// given only to who was allowed the first.
    async fn limit_export(
        &self,
        tx: &mut Tx<'_>,
        person: &Person,
        id: RowId,
        run: &RunRow,
        position: u32,
    ) -> Result<(), Fault> {
        let allowed = if position == 0 {
            let records = u64::try_from(run.rows.unwrap_or(0)).unwrap_or(u64::MAX);
            let (staff, second) = (person.staff(), person.second());
            let counted = self.outside.staff.export_personal(staff, second, records);
            counted.await?
        } else {
            let staff = person.staff().to_string();
            let first = tx.optional::<q::Downloaded>((id, Some(&*staff))).await?;
            first.is_some_and(|(count,)| count > 0)
        };
        if allowed {
            Ok(())
        } else {
            Err(ReportError::ReportNotPermitted.into())
        }
    }

    async fn record_download(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DownloadReport>,
        person: &Person,
        id: RowId,
        position: u32,
    ) -> Result<(), Fault> {
        let key = admitted.key().ok_or(invalid("idempotency_key"))?;
        let key = crate::model::row_of(&key.to_string())?;
        let staff = person.staff().to_string();
        let reason = person.reason().ok_or(GeneralError::ApprovalRequired)?;
        let reason = self
            .outside
            .key
            .seal(id.as_bytes(), reveal(reason).as_bytes())?;
        let position = i32::try_from(position).map_err(|_| invalid("position"))?;
        let params = (id, &*staff, key, position, self.now(), &reason);
        tx.run::<q::InsertDownload>(params).await?;
        Ok(())
    }

    /// Ends the files whose time has passed; a file that a return names stays.
    ///
    /// # Errors
    /// A database error or a store that does not answer.
    pub async fn expire(&self, context: &mut Context) -> Result<usize, Fault> {
        let now = self.now();
        let ended = context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.ExpireFiles"), |tx| {
                Box::pin(async move { Ok(tx.all::<q::ExpireRuns>((now,)).await?) })
            })
            .await?;
        for (file, parts) in &ended {
            let parts = u32::try_from(parts.unwrap_or(0)).unwrap_or(0);
            for part in 0..parts {
                if let Some(file) = file {
                    self.outside.files.remove(file, part).await?;
                }
            }
        }
        Ok(ended.len())
    }

    /// Asks for the runs whose schedule is due; returns how many could not be asked for. A
    /// report with personal columns is never scheduled, because nobody gives its reason.
    ///
    /// # Errors
    /// A database error or a port that does not answer.
    pub async fn schedule(&self, context: &mut Context) -> Result<usize, Fault> {
        let mut refused = 0_usize;
        for due in &self.settings().scheduled {
            let outcome = context
                .transaction_boxed::<_, Fault, _>(Cause::operation("report.Schedule"), |tx| {
                    Box::pin(async move { self.queue_scheduled(tx, due).await })
                })
                .await;
            match outcome {
                Ok(()) => {}
                Err(Fault::Refused(_) | Fault::General(_)) => {
                    refused = refused.saturating_add(1);
                }
                Err(fault) => return Err(fault),
            }
        }
        Ok(refused)
    }

    async fn queue_scheduled(&self, tx: &mut Tx<'_>, due: &Scheduled) -> Result<(), Fault> {
        let settings = self.settings();
        let definition = Self::definition(&settings, &due.definition_code);
        let definition = definition.ok_or(Fault::General(GeneralError::NotFound))?;
        let request = RequestReportRequest {
            definition_code: Code::parse(&due.definition_code)
                .map_err(|_| invalid("definition_code"))?,
            period_from: due.from,
            period_to: due.to,
            format: definition
                .formats
                .first()
                .copied()
                .unwrap_or(ReportFormat::Csv),
            parameters: Vec::new(),
        };
        let spec = Self::spec(&settings, &definition, &request)?;
        if spec.personal || spec.kind == "suspicious" {
            return Err(ReportError::ReportNotPermitted.into());
        }
        self.queue(tx, &spec, &self.schedule_id()).await?;
        Ok(())
    }

    /// Whether the receiver holds the rights now (RPT-028).
    async fn still_may(&self, staff: StaffId, spec: &Spec) -> Result<bool, Fault> {
        let Some(class) = class_permission(&spec.class) else {
            return Ok(false);
        };
        let rights = &self.outside.staff;
        let may = rights.holds(staff, VIEW).await? && rights.holds(staff, class).await?;
        let own = spec.class != "confidential" || rights.areas(staff).await?.contains(&spec.area);
        Ok(may && own)
    }

    pub(crate) async fn deliver_scheduled(
        &self,
        context: &mut Context,
        run: &RunRow,
    ) -> Result<(), Fault> {
        let spec = run.spec()?;
        let settings = self.settings();
        let definition = Self::definition(&settings, &spec.definition_code);
        let receivers = definition.map_or_else(Vec::new, |d| d.receivers);
        let (id, report): (RowId, ReportId) = (crate::model::row_of(&run.id)?, run.report_id()?);
        for staff in receivers {
            if !self.still_may(staff, &spec).await? {
                let alert = Alert::ReceiverRemoved(staff, report);
                self.outside.alerts.raise(alert).await?;
                continue;
            }
            let new = context
                .transaction_boxed::<_, Fault, _>(Cause::operation("report.Deliver"), |tx| {
                    Box::pin(async move {
                        let staff = staff.to_string();
                        Ok(tx.run::<q::InsertSent>((id, &*staff)).await?)
                    })
                })
                .await?;
            if new == 1 {
                self.outside
                    .alerts
                    .raise(Alert::ReportFor(staff, report))
                    .await?;
            }
        }
        Ok(())
    }
}

/// What the first part says about the whole file.
fn head(run: &RunRow, spec: &Spec) -> Result<FileHead, Fault> {
    let media = match spec.format.as_str() {
        "xml" => "application/xml",
        _ => "text/csv",
    };
    let hash = run.sha256.as_deref().ok_or(Fault::Damaged("hash"))?;
    // Read to see that the stored hash has its length before it is given out.
    unhex(hash)?;
    Ok(FileHead {
        kind: Code::parse("report").map_err(|_| Fault::Damaged("kind"))?,
        media_type: Code::parse(media).map_err(|_| Fault::Damaged("media type"))?,
        size_bytes: u64::try_from(run.size.unwrap_or(0)).map_err(|_| Fault::Damaged("size"))?,
        sha256: Hash::parse(hash).map_err(|_| Fault::Damaged("hash"))?,
    })
}
