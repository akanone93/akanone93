// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What leaves the module: parts of a file to a person with the right, scheduled reports to
//! their receivers, and the end of a file's time (RPT-025 to RPT-028).

use aws_lc_rs::digest;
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

/// How long a part may be on its way to the store before it counts as left over.
const GRACE_MILLIS: i64 = 600_000;

/// The run of a file named `<run>/<attempt>`.
pub(crate) fn owner_of(file: &str) -> &str {
    file.split_once('/').map_or(file, |(run, _)| run)
}

/// What the store answers is what was stored.
pub(crate) fn unchanged(sealed: &[u8], sum: &[u8]) -> Result<(), Fault> {
    let read = digest::digest(&digest::SHA256, sealed);
    if read.as_ref() == sum {
        Ok(())
    } else {
        Err(Fault::Damaged("part"))
    }
}

impl ReportModule {
    /// One part of a file. The first transaction checks the right, the state and the person and
    /// writes the access record; the store is asked when it has ended (`ARC-024`).
    pub(crate) async fn download(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::DownloadReport>,
        request: DownloadReportRequest,
    ) -> Result<DownloadReportResponse, Fault> {
        let person = self.person(admitted).await?;
        let (person, asked) = (&person, &request);
        let access = context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.DownloadReport"), |tx| {
                Box::pin(async move { self.allow_download(tx, admitted, person, asked).await })
            })
            .await?;
        let owner = owner_of(&access.file);
        let sealed = self.outside.files.get(owner, &access.reference).await?;
        unchanged(&sealed, &access.sum)?;
        let place = place(&access.file, request.position);
        let plain = self.outside.key.open(&place, &sealed)?;
        let parsed = PartContent::parse(&base64(&plain));
        Ok(DownloadReportResponse {
            part: FilePart {
                position: request.position,
                content: parsed.map_err(|_| Fault::Damaged("part"))?,
                head: access.head,
            },
            parts: access.parts,
        })
    }

    async fn allow_download(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DownloadReport>,
        person: &Person,
        request: &DownloadReportRequest,
    ) -> Result<Access, Fault> {
        // Every part is a call of its own under the key of the whole file.
        let once = Once::of(admitted, request, request.position)?;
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
            self.limit_export(tx, person, id, &run, request.position)
                .await?;
        }
        self.record_download(tx, admitted, person, id, request.position)
            .await?;
        let position = i32::try_from(request.position).map_err(|_| invalid("position"))?;
        let stored = tx.optional::<q::Part>((file, position)).await?;
        let (reference, sum) = stored.ok_or(Fault::Damaged("part"))?;
        Ok(Access {
            file: file.clone(),
            reference,
            sum,
            parts,
            head: (request.position == 0)
                .then(|| head(&run, &spec))
                .transpose()?,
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

    /// Ends the files whose time has passed and removes their parts; a file of a return
    /// stays for `report.retention` after it was sent. Returns how many were removed.
    ///
    /// # Errors
    /// A database error or a store that does not answer. The removal is repeated.
    pub async fn expire(&self, context: &mut Context) -> Result<usize, Fault> {
        let now = self.now();
        let retention = self.settings().retention;
        let retention = retention.and_then(|time| i64::try_from(time.as_millis()).ok());
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.ExpireFiles"), |tx| {
                Box::pin(async move {
                    tx.run::<q::ExpireRuns>((now, retention)).await?;
                    Ok(())
                })
            })
            .await?;
        self.remove_files(context).await
    }

    /// The store first, then the row: a part stays written down until the store has it no
    /// more.
    async fn remove_part(
        &self,
        context: &mut Context,
        (id, attempt, position, reference): &(RowId, i32, i32, String),
    ) -> Result<(), Fault> {
        self.outside.files.remove(reference).await?;
        let row = (*id, *attempt, *position);
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.PartGone"), |tx| {
                Box::pin(async move {
                    tx.run::<q::DropPart>(row).await?;
                    Ok(())
                })
            })
            .await
    }

    pub(crate) async fn remove_parts_of(
        &self,
        context: &mut Context,
        file: &str,
    ) -> Result<(), Fault> {
        let parts = context
            .read_boxed::<_, Fault, _>(|rx| {
                let file = file.to_owned();
                Box::pin(async move { Ok(rx.all::<q::PartsOf>((&*file,)).await?) })
            })
            .await?;
        for part in &parts {
            self.remove_part(context, part).await?;
        }
        Ok(())
    }

    /// What no run keeps any more: of an earlier attempt, or of a run that was stopped.
    async fn remove_unwanted(&self, context: &mut Context) -> Result<(), Fault> {
        let before = self.now().saturating_sub(GRACE_MILLIS);
        loop {
            let parts = context
                .read_boxed::<_, Fault, _>(|rx| {
                    Box::pin(async move { Ok(rx.all::<q::UnwantedParts>((before,)).await?) })
                })
                .await?;
            if parts.is_empty() {
                return Ok(());
            }
            for part in &parts {
                self.remove_part(context, part).await?;
            }
        }
    }

    async fn remove_files(&self, context: &mut Context) -> Result<usize, Fault> {
        self.remove_unwanted(context).await?;
        let mut removed = 0_usize;
        loop {
            let ended = context
                .read_boxed::<_, Fault, _>(|rx| {
                    Box::pin(async move { Ok(rx.all::<q::Unremoved>(()).await?) })
                })
                .await?;
            for (id, file, _) in &ended {
                if let Some(file) = file {
                    self.remove_parts_of(context, file).await?;
                }
                let id = *id;
                context
                    .transaction_boxed::<_, Fault, _>(Cause::operation("report.FileGone"), |tx| {
                        Box::pin(async move {
                            tx.run::<q::FileGone>((id,)).await?;
                            Ok(())
                        })
                    })
                    .await?;
                removed = removed.saturating_add(1);
            }
            if ended.len() < 100 {
                return Ok(removed);
            }
        }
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
        // One run for each period: newer data would else make another at every pass.
        let family = crate::runs::family_of(&spec)?;
        if tx.optional::<q::ScheduledBefore>((&family,)).await? == Some((true,)) {
            return Ok(());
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

    /// Tells the receivers of scheduled reports, one run or all that wait. A notice counts
    /// as given only when the port took it, so a fault repeats it (RPT-028).
    pub(crate) async fn notify(
        &self,
        context: &mut Context,
        only: Option<RowId>,
    ) -> Result<(), Fault> {
        let rows = context
            .read_boxed::<_, Fault, _>(|rx| {
                Box::pin(async move { Ok(rx.all::<q::PendingNotices>((only,)).await?) })
            })
            .await?;
        for (json,) in &rows {
            let run = RunRow::read(json)?;
            let done: Sent = serde_json::from_str(json).map_err(|_| Fault::Damaged("run"))?;
            self.notify_run(context, &run, &done.receivers).await?;
        }
        Ok(())
    }

    async fn notify_run(
        &self,
        context: &mut Context,
        run: &RunRow,
        done: &[String],
    ) -> Result<(), Fault> {
        let spec = run.spec()?;
        let settings = self.settings();
        let definition = Self::definition(&settings, &spec.definition_code);
        let receivers = definition.map_or_else(Vec::new, |d| d.receivers);
        let (id, report): (RowId, ReportId) = (crate::model::row_of(&run.id)?, run.report_id()?);
        let mut told = Vec::new();
        let mut outcome = Ok(());
        for staff in receivers {
            if done.contains(&staff.to_string()) {
                continue;
            }
            let alert = match self.still_may(staff, &spec).await {
                Ok(true) => Alert::ReportFor(staff, report),
                Ok(false) => Alert::ReceiverRemoved(staff, report),
                Err(fault) => {
                    outcome = Err(fault);
                    break;
                }
            };
            if let Err(fault) = self.outside.alerts.raise(alert).await {
                outcome = Err(fault.into());
                break;
            }
            told.push(staff.to_string());
        }
        let complete = outcome.is_ok();
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.Deliver"), |tx| {
                let told = told.clone();
                Box::pin(async move {
                    tx.run::<q::InsertSent>((id, &told)).await?;
                    if complete {
                        tx.run::<q::Notified>((id,)).await?;
                    }
                    Ok(())
                })
            })
            .await?;
        outcome
    }
}

/// What the first transaction of a download has allowed.
struct Access {
    file: String,
    reference: String,
    sum: Vec<u8>,
    parts: u32,
    head: Option<FileHead>,
}

/// The receivers of a run that were told already.
#[derive(serde::Deserialize)]
struct Sent {
    receivers: Vec<String>,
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
