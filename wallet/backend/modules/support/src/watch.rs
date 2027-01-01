// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What time brings to complaints (SUP-044, SUP-045), and the hand-over of their queue items
//! and answers. Each may run again and at the same time elsewhere.

use kit_contract::Code;
use kit_contract::shared::queue::{QueueItem, QueueKind, QueuePriority};
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};

use crate::case_view::{complaint_id, entity, party_of, reference_of};
use crate::convo::{note, seconds, uuid};
use crate::fault::Fault;
use crate::queries::{
    CaseDelivered, CloseAnswered, DelayNotices, EndWaiting, GroupOpen, MarkClaim, MarkLate,
    MarkOverdue, PassTime, WaitingCaseRow, WaitingCases, WatchCases,
};
use crate::tell;
use crate::{
    Alert, AnswerDocument, Ports, Settings, SupportComplaintDelayed, SupportComplaintEscalated,
    SupportEvent, SupportModule,
};

fn cause() -> Cause {
    Cause::operation("support.Sweep")
}

fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| Fault::Damaged("code"))
}

impl<P: Ports> SupportModule<P> {
    pub(crate) async fn sweep_complaints(
        &self,
        ctx: &mut Context,
        settings: &Settings,
    ) -> Result<(), Fault> {
        self.pass_time(ctx, settings).await?;
        self.alert_cases(ctx).await?;
        self.hand_over_cases(ctx).await
    }

    /// Time passes: escalation, the intermediate notice, the end of waiting and of the window.
    async fn pass_time(&self, ctx: &mut Context, settings: &Settings) -> Result<(), Fault> {
        let before = seconds(settings.notice_before);
        let reply = seconds(settings.customer_reply_time);
        self.boundaries.step_boundary(Boundary::new(
            "support.watch",
            "pass_time 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause(), |tx| {
            Box::pin(async move {
                for (row, party) in tx.take::<PassTime>(()).await? {
                    let id = complaint_id(row)?;
                    let event = SupportEvent::ComplaintEscalated(SupportComplaintEscalated {
                        complaint_id: id,
                        party_id: party_of(party)?,
                        level: 2,
                        reason_code: code("time")?,
                    });
                    tell::complaint(tx, id, event).await?;
                }
                for (row, party, number, due, state) in tx.take::<DelayNotices>((before,)).await? {
                    let id = complaint_id(row)?;
                    let reason = if state == "waiting_customer" {
                        "waiting_for_customer"
                    } else {
                        "in_progress"
                    };
                    let event = SupportEvent::ComplaintDelayed(SupportComplaintDelayed {
                        complaint_id: id,
                        party_id: party_of(party)?,
                        number: reference_of(&number)?,
                        due_at: due.0,
                        reason_code: code(reason)?,
                    });
                    tell::complaint(tx, id, event).await?;
                }
                tx.run::<EndWaiting>((reply,)).await?;
                tx.run::<CloseAnswered>(()).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Marked as alerted only after the alert was taken.
    async fn alert_cases(&self, ctx: &mut Context) -> Result<(), Fault> {
        let due = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<WatchCases>(()).await?) })
            })
            .await?;
        let of = |stage: &str| -> Vec<RowId> {
            due.iter().filter(|r| r.1 == stage).map(|r| r.0).collect()
        };
        let (claim, late, overdue) = (of("claim"), of("late"), of("overdue"));
        self.boundaries.step_boundary(Boundary::new(
            "support.watch",
            "alert_cases 1",
            Moment::BeforeSending,
        ));
        let claim_taken = !claim.is_empty()
            && self
                .ports
                .alert(Alert::ComplaintsUnclaimed(claim.len()))
                .await
                .is_some();
        self.boundaries.step_boundary(Boundary::new(
            "support.watch",
            "alert_cases 2",
            Moment::BeforeSending,
        ));
        let late_taken = !late.is_empty()
            && self
                .ports
                .alert(Alert::ComplaintsLate(late.len()))
                .await
                .is_some();
        self.boundaries.step_boundary(Boundary::new(
            "support.watch",
            "alert_cases 3",
            Moment::BeforeSending,
        ));
        let overdue_taken = !overdue.is_empty()
            && self
                .ports
                .alert(Alert::ComplaintsOverdue(overdue.len()))
                .await
                .is_some();
        self.boundaries.step_boundary(Boundary::new(
            "support.watch",
            "alert_cases 4",
            Moment::BeforeStoring,
        ));
        ctx.transaction_boxed(cause(), |tx| {
            let (claim, late, overdue) = (claim.clone(), late.clone(), overdue.clone());
            Box::pin(async move {
                if claim_taken {
                    tx.run::<MarkClaim>((&claim,)).await?;
                }
                if late_taken {
                    tx.run::<MarkLate>((&late,)).await?;
                }
                if overdue_taken {
                    tx.run::<MarkOverdue>((&overdue,)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Hands queue items and answers over; what is not taken stays for the next time.
    async fn hand_over_cases(&self, ctx: &mut Context) -> Result<(), Fault> {
        let waiting = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<WaitingCases>(()).await?) })
            })
            .await?;
        let ids: Vec<i64> = waiting.iter().map(|row| row.0).collect();
        self.mark_tried(ctx, &ids, &[], &[]).await?;
        for row in waiting {
            let id = row.0;
            let Some(document) = self.hand_one(ctx, row).await? else {
                continue;
            };
            self.boundaries.step_boundary(Boundary::new(
                "support.watch",
                "hand_over_cases 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(cause(), |tx| {
                let document = document.clone();
                Box::pin(async move {
                    tx.run::<CaseDelivered>((id, document.as_deref())).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }

    /// Nothing while the other part does not answer; else the reference of a released document,
    /// if there is one.
    async fn hand_one(
        &self,
        ctx: &mut Context,
        row: WaitingCaseRow,
    ) -> Result<Option<Option<String>>, Fault> {
        let (
            _,
            kind,
            case,
            number,
            party,
            group,
            priority,
            reason,
            due,
            outcome,
            why,
            body,
            authority,
            statement,
        ) = row;
        let id = complaint_id(case)?;
        if kind == "release" {
            let (Some(statement), Some(body), Some(authority)) = (statement, body, authority)
            else {
                return Err(Fault::Damaged("answer"));
            };
            let document = AnswerDocument {
                complaint: id,
                number,
                party: party_of(party)?,
                answer: uuid(statement)?,
                outcome: outcome.ok_or(Fault::Damaged("outcome"))?,
                reason_code: why.ok_or(Fault::Damaged("reason"))?,
                text: note(&self.keys.open_text(statement, &body)?)?,
                authority,
            };
            self.boundaries.step_boundary(Boundary::new(
                "support.watch",
                "hand_one 1",
                Moment::BeforeSending,
            ));
            let released = self.ports.release_answer(document).await;
            return Ok(released.map(|r| Some(r.as_str().to_owned())));
        }
        let item = match &group {
            Some(group) => code(group)?,
            None => code(&id.to_string())?,
        };
        if kind == "withdraw" {
            // An item of many cases is taken back when the last of them is done.
            if let Some(group) = group {
                let open = ctx
                    .read_boxed(|rx| {
                        let group = group.clone();
                        Box::pin(async move {
                            Ok::<_, Fault>(rx.optional::<GroupOpen>((&group,)).await?)
                        })
                    })
                    .await?;
                if open.is_none_or(|o| o.0) {
                    return Ok(Some(None));
                }
            }
            self.boundaries.step_boundary(Boundary::new(
                "support.watch",
                "hand_one 2",
                Moment::BeforeSending,
            ));
            return Ok(self.ports.withdraw_case(item).await.map(|()| None));
        }
        let priority = QueuePriority::of(&priority).ok_or(Fault::Damaged("priority"))?;
        let item = QueueItem {
            id: item,
            kind: QueueKind::Complaints,
            subject_id: entity(id)?,
            party_id: Some(party_of(party)?),
            priority,
            deadline_at: Some(due.0),
            reason_code: code(&reason)?,
        };
        self.boundaries.step_boundary(Boundary::new(
            "support.watch",
            "hand_one 3",
            Moment::BeforeSending,
        ));
        Ok(self.ports.queue_case(item).await.map(|()| None))
    }
}
