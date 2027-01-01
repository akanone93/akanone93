// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What is left to be done by the program, again and again: scanning, telling, alerting and
//! the ends that time brings. Each may run again and at the same time elsewhere.

use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment, Round};
use kit_ids::{ConversationId, PartyId};

use crate::content::kind_of;
use crate::convo::{seconds, uuid};
use crate::fault::Fault;
use crate::queries::{
    Abandon, CloseSolved, DeskAlerted, DropParts, LateDesk, LateScans, LateTurns, MarkTried, Parts,
    QueueClosed, ReleaseClaims, ScanRow, ScansAlerted, SolveIdle, TakeScan, TakeUntold, Told,
    Verdict,
};
use crate::{Alert, Finding, Ports, Settings, SupportMediaType, SupportModule};

/// How long a taken file is left to whoever took it.
const RETRY_SECONDS: i64 = 60;

fn cause() -> Cause {
    Cause::operation("support.Sweep")
}

impl<P: Ports> SupportModule<P> {
    /// Scans one waiting file; `false` if none is due. Without an answer of the scanner, or
    /// with one for other bytes, the file stays `checking`.
    ///
    /// # Errors
    /// Of the database, or a stored value that cannot be read.
    pub async fn scan_next(&self, ctx: &mut Context) -> Result<bool, crate::SweepFailed> {
        Ok(self.scan_one(ctx).await?)
    }

    async fn scan_one(&self, ctx: &mut Context) -> Result<bool, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "support.sweeps",
            "scan_one 1",
            Moment::BeforeChange,
        ));
        let taken: Option<ScanRow> = ctx
            .transaction_boxed(cause(), |tx| {
                Box::pin(async move {
                    let mut rows = tx.take::<TakeScan>((RETRY_SECONDS,)).await?;
                    Ok::<_, Fault>(rows.pop())
                })
            })
            .await?;
        let Some((id, _, _, media, sha)) = taken else {
            return Ok(false);
        };
        self.boundaries.step_boundary(Boundary::new(
            "support.sweeps",
            "scan_one 2",
            Moment::BeforeChange,
        ));
        let parts = ctx
            .transaction_boxed(cause(), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.all::<Parts>((id,)).await?) })
            })
            .await?;
        let content = self.joined(&parts)?;
        let media = SupportMediaType::of(&media).ok_or(Fault::Damaged("media"))?;
        let file = uuid(id)?;
        let kind = if kind_of(media).code() == "voice" {
            "voice"
        } else if media == SupportMediaType::Pdf {
            "document"
        } else {
            "image"
        };
        self.boundaries.step_boundary(Boundary::new(
            "support.sweeps",
            "scan_one 3",
            Moment::BeforeSending,
        ));
        let Some(verdict) = self.ports.scan(file.as_str(), kind, &content).await else {
            return Ok(true);
        };
        if verdict.sha256.as_slice() != sha.as_slice() {
            return Ok(true);
        }
        let finding = verdict.finding.map(Finding::code);
        self.boundaries.step_boundary(Boundary::new(
            "support.sweeps",
            "scan_one 4",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(cause(), |tx| {
            let sha = sha.clone();
            Box::pin(async move {
                let state = if finding.is_some() {
                    "rejected"
                } else {
                    "clean"
                };
                tx.run::<Verdict>((id, state, &sha, finding)).await?;
                if finding.is_some() {
                    tx.run::<DropParts>((&[id],)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await?;
        Ok(true)
    }

    /// The ends that time brings, the telling of senders and the alerts of staff.
    ///
    /// # Errors
    /// Of the database, or unknown settings.
    pub async fn sweep(&self, ctx: &mut Context) -> Result<(), crate::SweepFailed> {
        Ok(self.sweep_all(ctx).await?)
    }

    /// Notes what is tried now, before anything is asked, so that the next time begins with
    /// what waits longest: entries that stay stuck never hold up new ones.
    pub(crate) async fn mark_tried(
        &self,
        ctx: &mut Context,
        cases: &[i64],
        disputes: &[i64],
        money: &[RowId],
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "support.sweeps",
            "mark_tried 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause(), |tx| {
            Box::pin(async move {
                tx.run::<MarkTried>((cases, disputes, money)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn sweep_all(&self, ctx: &mut Context) -> Result<(), Fault> {
        let settings = self.settings().await?;
        let idle = seconds(settings.conversation_idle);
        let reopen = seconds(settings.conversation_reopen);
        let claim = seconds(settings.claim_idle);
        let external = settings.external_desk;
        let answer = seconds(settings.assistant_timeout);
        self.boundaries.step_boundary(Boundary::new(
            "support.sweeps",
            "sweep_all 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause(), |tx| {
            Box::pin(async move {
                abandon(tx).await?;
                tx.run::<LateTurns>((answer,)).await?;
                let solved = tx.all::<SolveIdle>((idle,)).await?;
                if external && !solved.is_empty() {
                    let ids: Vec<RowId> = solved.iter().map(|r| r.0).collect();
                    tx.run::<QueueClosed>((&ids,)).await?;
                }
                tx.all::<CloseSolved>((reopen,)).await?;
                tx.run::<ReleaseClaims>((claim,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await?;
        let mut round = Round::new();
        round.note(self.sweep_calls(ctx).await);
        round.note(self.sweep_notices(ctx).await);
        round.note(self.tell_rejected(ctx).await);
        round.note(self.sweep_complaints(ctx, &settings).await);
        round.note(self.alert_late(ctx, &settings).await);
        round.end()
    }

    async fn tell_rejected(&self, ctx: &mut Context) -> Result<(), Fault> {
        let waiting = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<TakeUntold>(()).await?) })
            })
            .await?;
        let mut told = Vec::new();
        for (file, conversation, party, finding) in waiting {
            let party =
                PartyId::from_bytes(*party.as_bytes()).map_err(|_| Fault::Damaged("party"))?;
            let conversation = ConversationId::from_bytes(*conversation.as_bytes())
                .map_err(|_| Fault::Damaged("id"))?
                .to_string();
            let finding = finding.as_deref().and_then(Finding::of);
            let finding = finding.unwrap_or(Finding::Unreadable);
            self.boundaries.step_boundary(Boundary::new(
                "support.sweeps",
                "tell_rejected 1",
                Moment::BeforeSending,
            ));
            let sent = self.ports.file_rejected(party, &conversation, finding);
            if sent.await.is_some() {
                told.push(file);
            }
        }
        if !told.is_empty() {
            self.boundaries.step_boundary(Boundary::new(
                "support.sweeps",
                "tell_rejected 2",
                Moment::BeforeStoring,
            ));
            ctx.transaction_boxed(cause(), |tx| {
                let told = told.clone();
                Box::pin(async move {
                    tx.run::<Told>((&told,)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }

    /// Marked as alerted only after the alert was taken.
    async fn alert_late(&self, ctx: &mut Context, settings: &Settings) -> Result<(), Fault> {
        let scan = seconds(settings.scan_timeout);
        let desk = seconds(settings.desk_delay_alert);
        let (files, messages) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let files = rx.all::<LateScans>((scan,)).await?;
                    let messages = rx.all::<LateDesk>((desk,)).await?;
                    Ok::<_, Fault>((files, messages))
                })
            })
            .await?;
        let files: Vec<RowId> = files.into_iter().map(|r| r.0).collect();
        let messages: Vec<i64> = messages.into_iter().map(|r| r.0).collect();
        self.boundaries.step_boundary(Boundary::new(
            "support.sweeps",
            "alert_late 1",
            Moment::BeforeSending,
        ));
        let alerted = !files.is_empty()
            && self
                .ports
                .alert(Alert::ScanOverdue(files.len()))
                .await
                .is_some();
        self.boundaries.step_boundary(Boundary::new(
            "support.sweeps",
            "alert_late 2",
            Moment::BeforeSending,
        ));
        let delayed = !messages.is_empty()
            && self
                .ports
                .alert(Alert::DeskDelayed(messages.len()))
                .await
                .is_some();
        self.boundaries.step_boundary(Boundary::new(
            "support.sweeps",
            "alert_late 3",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(cause(), |tx| {
            let (files, messages) = (files.clone(), messages.clone());
            Box::pin(async move {
                if alerted {
                    tx.run::<ScansAlerted>((&files,)).await?;
                }
                if delayed {
                    tx.run::<DeskAlerted>((&messages,)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

/// A file of which parts are missing after 24 hours is refused and its parts are deleted.
async fn abandon(tx: &mut Tx<'_>) -> Result<(), Fault> {
    let gone: Vec<RowId> = tx
        .all::<Abandon>(())
        .await?
        .into_iter()
        .map(|r| r.0)
        .collect();
    if !gone.is_empty() {
        tx.run::<DropParts>((&gone,)).await?;
    }
    Ok(())
}
