// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Sending a return (RPT-033, RPT-034). The state says "sending" before the file leaves, and
//! only a receipt ends it. What is unknown stays so and is sent again under one reference.

use kit_contract::{Admitted, Token};
use kit_db::{Cause, Context, RowId, Tx};

use crate::model::{Once, Seen, code, hex, instant, invalid, reveal, row_of, sha256, uuid_of};
use crate::queries as q;
use crate::returns::{SubRow, attached, lock, read, shown};
use crate::runs::RunRow;
use crate::seal::place;
use crate::{
    Alert, Fault, ReportChannel, ReportError, ReportEvent, ReportModule, ReportSubmitted, Sent,
    SubmitReportRequest, SubmitReportResponse, op,
};

/// A return that was marked and must now leave.
#[derive(Clone)]
struct Leaving {
    reference: String,
    obligation: String,
    file: String,
    parts: i32,
    sha256: String,
}

fn leaving(sub: &SubRow, run: &RunRow, reference: String) -> Result<Leaving, Fault> {
    Ok(Leaving {
        reference,
        obligation: sub.obligation_code.clone(),
        file: run.file_ref.clone().ok_or(Fault::Damaged("file"))?,
        parts: run.parts.ok_or(Fault::Damaged("parts"))?,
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
        let next = context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.SubmitReport"), |tx| {
                let (once, request) = (&once, &request);
                Box::pin(async move { self.mark(tx, once, id, request).await })
            })
            .await?;
        if let Some(leaving) = next {
            match self.send(&leaving).await {
                Sent::Receipt(receipt) => self.store_receipt(context, id, receipt).await?,
                // It certainly did not leave: approved again, and repeated by `resend`.
                Sent::NotSent => self.take_back(context, id).await?,
                Sent::Unknown => {}
            }
        }
        let submission = context
            .transaction_boxed::<_, Fault, _>(Cause::operation("report.SubmitReport"), |tx| {
                Box::pin(async move { shown(&read(tx, id).await?, Vec::new()) })
            })
            .await?;
        Ok(SubmitReportResponse { submission })
    }

    /// Checks that the file may leave and marks it; a download is complete at once.
    async fn mark(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        id: RowId,
        request: &SubmitReportRequest,
    ) -> Result<Option<Leaving>, Fault> {
        let seen = once.take(tx).await?;
        self.mark_overdue(tx).await?;
        let sub = lock(tx, id).await?;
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

    /// Hands the file to the connector. A file that cannot be read never left; a receipt
    /// that has no form is no receipt.
    async fn send(&self, leaving: &Leaving) -> Sent {
        let mut bytes = Vec::new();
        for part in 0..u32::try_from(leaving.parts).unwrap_or(0) {
            let Ok(sealed) = self.outside.files.get(&leaving.file, part).await else {
                return Sent::NotSent;
            };
            let Ok(mut plain) = self.outside.key.open(&place(&leaving.file, part), &sealed) else {
                return Sent::NotSent;
            };
            bytes.append(&mut plain);
        }
        // Only the approved bytes leave.
        if hex(&sha256(&bytes)) != leaving.sha256 {
            return Sent::NotSent;
        }
        let delivery = &self.outside.delivery;
        let sent = delivery.send(&leaving.reference, &leaving.obligation, &bytes);
        match sent.await {
            Sent::Receipt(receipt) if receipt.len() <= 200 && Token::parse(&receipt).is_ok() => {
                Sent::Receipt(receipt)
            }
            Sent::Receipt(_) => Sent::Unknown,
            other => other,
        }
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
                return Ok(without);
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
        if let Sent::Receipt(receipt) = self.send(&leaving).await {
            self.store_receipt(context, id, receipt).await?;
            return Ok(true);
        }
        let limit = self
            .settings()
            .send_alert_after
            .as_secs()
            .clamp(300, 86_400);
        let limit = i64::try_from(limit).unwrap_or(300).saturating_mul(1000);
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
