// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Sending a return (RPT-033, RPT-034). The state says "sending" before the file leaves, and
//! only a receipt ends it. What is unknown stays so and is sent again under one reference.

use kit_contract::{Admitted, Signed, Token};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::StaffId;

use crate::delivery::{owner_of, unchanged};
use crate::model::{Once, Seen, code, hex, instant, invalid, reveal, row_of, sha256, uuid_of};
use crate::queries as q;
use crate::returns::{SubRow, attached, lock, missing, read, shown};
use crate::runs::RunRow;
use crate::seal::place;
use crate::suspicious;
use crate::{
    Alert, Fault, ReportChannel, ReportError, ReportEvent, ReportModule, ReportSubmitted, Sent,
    SubmitReportRequest, SubmitReportResponse, op,
};

/// A file that was marked and must now leave.
#[derive(Clone)]
pub(crate) struct Leaving {
    reference: String,
    obligation: String,
    source: Source,
    sha256: String,
}

#[derive(Clone)]
enum Source {
    /// Parts of the file of a run in the store.
    Parts { file: String, parts: i32 },
    /// A report of suspicion, sealed for this row.
    Sealed(RowId, Vec<u8>),
}

impl Leaving {
    pub(crate) fn sealed(
        reference: String,
        obligation: &str,
        sha256: String,
        (row, content): (RowId, Vec<u8>),
    ) -> Self {
        Self {
            reference,
            obligation: obligation.to_owned(),
            source: Source::Sealed(row, content),
            sha256,
        }
    }
}

fn leaving(sub: &SubRow, run: &RunRow, reference: String) -> Result<Leaving, Fault> {
    Ok(Leaving {
        reference,
        obligation: sub.obligation_code.clone(),
        source: Source::Parts {
            file: run.file_ref.clone().ok_or(Fault::Damaged("file"))?,
            parts: run.parts.ok_or(Fault::Damaged("parts"))?,
        },
        // The approved hash, not only that of the run.
        sha256: sub.sha256.clone().ok_or(Fault::Damaged("hash"))?,
    })
}

/// The same obligation and file give the same reference, so the authority takes them once.
fn reference(sub: &SubRow) -> String {
    let hash = sub.sha256.as_deref().and_then(|hash| hash.get(..32));
    format!("{}.{}", sub.id, hash.unwrap_or_default())
}

impl ReportModule {
    pub(crate) async fn submit(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::SubmitReport>,
        request: SubmitReportRequest,
    ) -> Result<SubmitReportResponse, Fault> {
        let once = Once::of(admitted, &request, 0)?;
        let id = row_of(request.submission_id.as_str())?;
        let sender = admitted.evidence().signed().map(Signed::staff);
        let sender = sender.ok_or(GeneralError::NotAllowed)?;
        let next = context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.SubmitReport"), |tx| {
                let (once, request) = (&once, &request);
                Box::pin(async move { self.mark(tx, once, sender, id, request).await })
            })
            .await?;
        if let Some(leaving) = next {
            let sar = matches!(leaving.source, Source::Sealed(..));
            let boundary = Boundary::new("report.Submit", "send", Moment::BeforeSending);
            self.boundaries.step_boundary(boundary);
            match self.send(context, &leaving).await {
                Sent::Receipt(receipt) if sar => self.receive_sar(context, id, receipt).await?,
                Sent::Receipt(receipt) => self.store_receipt(context, id, receipt).await?,
                // It certainly did not leave: approved again, and repeated by `resend`.
                Sent::NotSent if sar => self.take_back_sar(context, id).await?,
                Sent::NotSent => self.take_back(context, id).await?,
                Sent::Unknown => {}
            }
        }
        let submission = context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.SubmitReport"), |tx| {
                Box::pin(async move {
                    let sub = match read(tx, id).await {
                        Ok(sub) => sub,
                        Err(Fault::General(GeneralError::NotFound)) => {
                            suspicious::read(tx, id).await?.ok_or_else(missing)?
                        }
                        Err(fault) => return Err(fault),
                    };
                    shown(&sub, Vec::new())
                })
            })
            .await?;
        Ok(SubmitReportResponse { submission })
    }

    /// Checks that the file may leave and marks it; a download is complete at once.
    async fn mark(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        sender: StaffId,
        id: RowId,
        request: &SubmitReportRequest,
    ) -> Result<Option<Leaving>, Fault> {
        let seen = once.take(tx).await?;
        self.mark_overdue(tx).await?;
        if tx.lock::<q::LockSubmission>(&[id]).await?.is_empty() {
            let repeated = matches!(seen, Seen::Before(_));
            return self.mark_sar(tx, sender, repeated, id, request).await;
        }
        let sub = read(tx, id).await?;
        let gone = sub.state == "submitted" || sub.sending_since.is_some();
        if gone && matches!(seen, Seen::Before(_)) {
            return Ok(None);
        }
        let ready = matches!(&*sub.state, "approved" | "overdue") && sub.approver.is_some();
        if gone || !ready || sub.sha256.as_deref() != Some(request.sha256.as_str()) {
            return Err(ReportError::SubmissionState.into());
        }
        let (run, current) = attached(tx, &sub).await?;
        if !current {
            return Err(ReportError::SubmissionState.into());
        }
        let late_reason = if sub.state == "overdue" {
            let note = request.late_reason.as_ref().ok_or(invalid("late_reason"))?;
            let text = reveal(note.text()).as_bytes();
            Some(self.outside.key.seal(id.as_bytes(), text)?)
        } else {
            None
        };
        let download = request.channel == ReportChannel::Download;
        let hand_over = request.hand_over_reference.as_ref().map(Token::as_str);
        if download != hand_over.is_some() {
            return Err(invalid("hand_over_reference"));
        }
        if download {
            // Nothing was handed over that nobody fetched.
            let fetched = tx
                .optional::<q::Downloaded>((row_of(&run.id)?, None))
                .await?;
            if fetched.is_none_or(|(count,)| count <= 0) {
                return Err(ReportError::SubmissionState.into());
            }
        }
        let reference = reference(&sub);
        let channel = if download { "download" } else { "connector" };
        let params = (id, self.now(), channel, &*reference, late_reason);
        if tx.run::<q::StartSending>(params).await? != 1 {
            return Err(ReportError::SubmissionState.into());
        }
        if let Some(receipt) = hand_over {
            self.receive(tx, id, receipt).await?;
            return Ok(None);
        }
        leaving(&sub, &run, reference).map(Some)
    }

    /// Stores the receipt and publishes `report.submitted`, once.
    async fn receive(&self, tx: &mut Tx<'_>, id: RowId, receipt: &str) -> Result<(), Fault> {
        if tx.run::<q::Receipt>((id, receipt, self.now())).await? != 1 {
            return Ok(());
        }
        let sub = read(tx, id).await?;
        let (run, _) = attached(tx, &sub).await?;
        let event = ReportEvent::Submitted(ReportSubmitted {
            report_id: run.report_id()?,
            obligation_code: code(&sub.obligation_code)?,
            time: instant(self.now())?,
        });
        kit_events::write(tx, uuid_of(id), &event).await?;
        Ok(())
    }

    async fn store_receipt(
        &self,
        context: &mut Context,
        id: RowId,
        receipt: String,
    ) -> Result<(), Fault> {
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.StoreReceipt"), |tx| {
                let receipt = receipt.clone();
                Box::pin(async move { self.receive(tx, id, &receipt).await })
            })
            .await
    }

    async fn take_back(&self, context: &mut Context, id: RowId) -> Result<(), Fault> {
        context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.NotSent"), |tx| {
                Box::pin(async move {
                    tx.run::<q::NotSent>((id,)).await?;
                    Ok(())
                })
            })
            .await
    }

    async fn bytes_of(&self, context: &mut Context, source: &Source) -> Result<Vec<u8>, Fault> {
        match source {
            Source::Sealed(id, body) => self.outside.key.open(id.as_bytes(), body),
            Source::Parts { file, parts } => {
                let mut bytes = Vec::new();
                for part in 0..u32::try_from(*parts).unwrap_or(0) {
                    let position = i32::try_from(part).map_err(|_| Fault::Damaged("parts"))?;
                    let wanted = file.clone();
                    let row = context
                        .read_boxed::<_, Fault, _>(|rx| {
                            let wanted = wanted.clone();
                            Box::pin(async move {
                                Ok(rx.optional::<q::Part>((&*wanted, position)).await?)
                            })
                        })
                        .await?;
                    let (reference, sum) = row.ok_or(Fault::Damaged("part"))?;
                    let sealed = self.outside.files.get(owner_of(file), &reference).await?;
                    unchanged(&sealed, &sum)?;
                    bytes.append(&mut self.outside.key.open(&place(file, part), &sealed)?);
                }
                Ok(bytes)
            }
        }
    }

    pub(crate) fn alert_after_millis(&self) -> i64 {
        let limit = self.settings().send_alert_after.as_secs();
        let limit = i64::try_from(limit.clamp(300, 86_400)).unwrap_or(300);
        limit.saturating_mul(1000)
    }

    /// Hands the file to the connector. A file that cannot be read never left; a receipt
    /// that has no form is no receipt.
    pub(crate) async fn send(&self, context: &mut Context, leaving: &Leaving) -> Sent {
        let Ok(bytes) = self.bytes_of(context, &leaving.source).await else {
            return Sent::NotSent;
        };
        // Only the approved bytes leave.
        if hex(&sha256(&bytes)) != leaving.sha256 {
            return Sent::NotSent;
        }
        let delivery = &self.outside.delivery;
        let boundary = Boundary::new("report.Send", "send", Moment::BeforeSending);
        self.boundaries.step_boundary(boundary);
        let sent = delivery.send(&leaving.reference, &leaving.obligation, &bytes);
        sent.await.checked()
    }

    /// Repeats every return that has no receipt, under its reference, and alerts after
    /// `report.sendAlertAfter`; returns how many are still without one.
    ///
    /// # Errors
    /// A database error or a port that does not answer.
    pub async fn resend(&self, context: &mut Context) -> Result<usize, Fault> {
        let mut without = 0_usize;
        let mut after = None;
        loop {
            let rows = context
                .read_boxed::<_, Fault, _>(|rx| {
                    Box::pin(async move { Ok(rx.all::<q::Unsent>((after,)).await?) })
                })
                .await?;
            for (json,) in &rows {
                let sub = SubRow::read(json)?;
                after = Some(row_of(&sub.id)?);
                if !self.send_again(context, &sub).await? {
                    without = without.saturating_add(1);
                }
            }
            if rows.len() < 100 {
                let sars = self.resend_sars(context).await?;
                return Ok(without.saturating_add(sars));
            }
        }
    }

    /// Whether the return now has its receipt.
    async fn send_again(&self, context: &mut Context, sub: &SubRow) -> Result<bool, Fault> {
        let id = row_of(&sub.id)?;
        let next = context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.Resend"), |tx| {
                Box::pin(async move { self.mark_again(tx, id).await })
            })
            .await?;
        let Some(leaving) = next else {
            return Ok(false);
        };
        let boundary = Boundary::new("report.SendAgain", "send", Moment::BeforeSending);
        self.boundaries.step_boundary(boundary);
        if let Sent::Receipt(receipt) = self.send(context, &leaving).await {
            self.store_receipt(context, id, receipt).await?;
            return Ok(true);
        }
        let limit = self.alert_after_millis();
        let since = sub.sending_since.unwrap_or(sub.due_at);
        if !sub.alerted && self.now().saturating_sub(since) >= limit {
            let alert = Alert::NoReceipt(sub.obligation_code.clone());
            self.outside.alerts.raise(alert).await?;
            context
                .transaction_boxed::<_, Fault, _>(Cause::operation("report.Resend"), |tx| {
                    Box::pin(async move {
                        tx.run::<q::MarkAlerted>((id,)).await?;
                        Ok(())
                    })
                })
                .await?;
        }
        Ok(false)
    }

    async fn mark_again(&self, tx: &mut Tx<'_>, id: RowId) -> Result<Option<Leaving>, Fault> {
        let sub = lock(tx, id).await?;
        let Some(reference) = sub.send_ref.clone() else {
            return Ok(None);
        };
        if sub.state == "submitted" || sub.approver.is_none() {
            return Ok(None);
        }
        let (run, current) = attached(tx, &sub).await?;
        if sub.sending_since.is_none() {
            // A file that was corrected meanwhile needs a new approval (RPT-032).
            if !current {
                return Ok(None);
            }
            let params = (id, self.now(), "connector", &*reference, None);
            if tx.run::<q::StartSending>(params).await? != 1 {
                return Ok(None);
            }
        }
        leaving(&sub, &run, reference).map(Some)
    }
}
