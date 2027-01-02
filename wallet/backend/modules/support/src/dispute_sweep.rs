// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The work of disputes that the program calls again and again: evidence, what has to leave,
//! the watch over periods and closing. Each step may be done again.

use kit_contract::Code;
use kit_contract::shared::queue::{QueueItem, QueueKind, QueuePriority};
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment, Round};
use serde_json::{Value, json};

use crate::dispute_row::{DisputeRow, subject};
use crate::fault::Fault;
use crate::queries::{
    AddEvidence, AskMoney, CloseDisputes, Collecting, CreditsDue, DisputeDelivered,
    DisputeOutboxDue, DisputeOutboxRow, EndCollecting, GroupOpen, MarkCredit, MarkProvisionalLate,
    MoneyOf, QueueDispute, RaiseExecution, Silence, StepFailed,
};
use crate::tricked::{TRICKED, failing};
use crate::{
    Alert, DisputeNotice, Evidence, OtherSideQuestion, Ports, Protection, SupportModule,
    SweepFailed,
};

pub(crate) fn work() -> Cause {
    Cause::operation("support.Disputes")
}

fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| Fault::Damaged("code"))
}

impl<P: Ports> SupportModule<P> {
    /// Collects evidence, delivers what waits, moves money through its owner, watches the
    /// periods and closes what is over.
    ///
    /// # Errors
    /// Of the database; what was not done is done the next time.
    pub async fn dispute_sweep(&self, ctx: &mut Context) -> Result<(), SweepFailed> {
        let mut round = Round::new();
        round.note(self.collect_evidence(ctx).await);
        round.note(self.watch_dates(ctx).await);
        round.note(self.raise_overdue(ctx).await);
        round.note(self.watch_credits(ctx).await);
        round.note(self.watch_deceptions(ctx).await);
        round.note(self.watch_claims(ctx).await);
        round.note(self.watch_receiver_claims(ctx).await);
        round.note(self.move_money(ctx).await);
        round.note(self.deliver_disputes(ctx).await);
        round.note(self.close_disputes(ctx).await);
        round.end()?;
        Ok(())
    }

    pub(crate) fn dispute_rows(rows: &[(String,)]) -> Result<Vec<DisputeRow>, Fault> {
        rows.iter().map(|r| DisputeRow::read(&r.0)).collect()
    }

    /// SUP-063: the module collects what the other parts hold, and asks nobody for it.
    async fn collect_evidence(&self, ctx: &mut Context) -> Result<(), Fault> {
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<Collecting>(()).await?) })
            })
            .await?;
        for row in Self::dispute_rows(&rows)? {
            let tricked = row.word("kind")? == TRICKED;
            let found = if tricked {
                self.deceived_evidence(ctx, &row).await?
            } else {
                let found = self.ports.evidence(&row.kind()?, row.movement()?).await;
                found.map(|found| vec![found])
            };
            let Some(found) = found else {
                continue;
            };
            let failing = tricked.then(|| failing(&found)).flatten();
            let found = found.concat();
            // SUP-073: without the records of both sides it waits, until its time has passed.
            let complete = both_sides(&row, &found)?;
            if !complete && row.text("overdue_at").is_none() {
                continue;
            }
            let id = row.row()?;
            let waits = row.other_party()?.is_some() && row.text("other_time").is_some();
            let next = if waits {
                "waiting_other_side"
            } else {
                "deciding"
            };
            let items = written(&found);
            self.boundaries.step_boundary(Boundary::new(
                "support.dispute_sweep",
                "collect_evidence 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(work(), |tx| {
                let items = items.clone();
                Box::pin(async move {
                    if tx.run::<EndCollecting>((id, next)).await? == 0 {
                        return Ok(());
                    }
                    tx.run::<AddEvidence>((id, &*items)).await?;
                    if tricked {
                        self.note_failing(tx, id, failing).await?;
                    }
                    if !complete {
                        tx.run::<QueueDispute>((id, "queue", "evidence_incomplete", "high"))
                            .await?;
                    }
                    if next == "waiting_other_side" {
                        tx.run::<QueueDispute>((id, "other_side", "asked", "normal"))
                            .await?;
                    }
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }

    /// SUP-091 and SUP-065: the credit by rule, and what staff did not do in time.
    async fn watch_credits(&self, ctx: &mut Context) -> Result<(), Fault> {
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<CreditsDue>(()).await?) })
            })
            .await?;
        let (mut above, mut late) = (0_usize, 0_usize);
        for row in Self::dispute_rows(&rows)? {
            // Time that the database compares is the database's own.
            let passed = row.flag("credit_passed") == Some(true);
            let amount = row.number_at("amount")?;
            let most = row.number_at("credit_max")?.min(amount);
            let id = row.row()?;
            self.boundaries.step_boundary(Boundary::new(
                "support.dispute_sweep",
                "watch_credits 1",
                Moment::BeforeChange,
            ));
            let marked = ctx
                .transaction_boxed(work(), |tx| {
                    Box::pin(async move {
                        tx.lock::<crate::queries::LockDispute>(&[id]).await?;
                        let money = tx.all::<MoneyOf>((id,)).await?;
                        let booked: i64 = money
                            .iter()
                            .filter(|m| m.0 == "provisional_credit" && m.1 != "refused")
                            .map(|m| m.2)
                            .sum();
                        if passed && most > booked {
                            let ask = (id, "dispute_credit", 0, most.saturating_sub(booked), None);
                            tx.run::<AskMoney>(ask).await?;
                        }
                        if amount > most {
                            tx.run::<QueueDispute>((id, "queue", "credit_above_limit", "high"))
                                .await?;
                        }
                        tx.run::<MarkCredit>((id, passed)).await?;
                        Ok::<_, Fault>(())
                    })
                })
                .await;
            marked?;
            above = above.saturating_add(usize::from(amount > most && !passed));
            late = late.saturating_add(usize::from(passed));
        }
        self.boundaries.step_boundary(Boundary::new(
            "support.dispute_sweep",
            "watch_credits 2",
            Moment::BeforeChange,
        ));
        let provisional = ctx
            .transaction_boxed(work(), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.run::<MarkProvisionalLate>(()).await?) })
            })
            .await?;
        let provisional = usize::try_from(provisional).unwrap_or(usize::MAX);
        for (count, alert) in [
            (above, Alert::CreditAboveLimit(above)),
            (late, Alert::CreditLate(late)),
            (provisional, Alert::ProvisionalLate(provisional)),
        ] {
            if count > 0 {
                self.boundaries.step_boundary(Boundary::new(
                    "support.dispute_sweep",
                    "watch_credits 3",
                    Moment::BeforeSending,
                ));
                let _ = self.ports.alert(alert).await;
            }
        }
        Ok(())
    }

    async fn deliver_disputes(&self, ctx: &mut Context) -> Result<(), Fault> {
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<DisputeOutboxDue>(()).await?) })
            })
            .await?;
        let ids: Vec<i64> = rows.iter().map(|row| row.0).collect();
        self.mark_tried(ctx, &[], &ids, &[]).await?;
        for row in rows {
            let entry = row.0;
            let delivered = self.deliver_entry(ctx, &row).await?;
            let failed_step = !delivered && row.1 == "protect";
            if !delivered && !failed_step {
                continue;
            }
            self.boundaries.step_boundary(Boundary::new(
                "support.dispute_sweep",
                "deliver_disputes 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(work(), |tx| {
                Box::pin(async move {
                    if failed_step {
                        tx.run::<StepFailed>((entry,)).await?;
                    } else {
                        tx.run::<DisputeDelivered>((entry,)).await?;
                    }
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }

    /// Whether the other part has taken it.
    async fn deliver_entry(
        &self,
        ctx: &mut Context,
        row: &DisputeOutboxRow,
    ) -> Result<bool, Fault> {
        let (_, kind, word, priority, _, document) = row;
        let dispute = DisputeRow::read(document)?;
        let id = dispute.id()?;
        let taken = match kind.as_str() {
            "queue" => {
                let due = if word == "provisional_credit" {
                    dispute.moment("provisional_due_ms")?
                } else {
                    dispute.moment("due_ms")?
                };
                let item = QueueItem {
                    id: code(dispute.word("queue_item")?)?,
                    kind: QueueKind::Disputes,
                    subject_id: subject(id)?,
                    party_id: Some(dispute.party()?),
                    priority: QueuePriority::of(priority).ok_or(Fault::Damaged("priority"))?,
                    deadline_at: Some(due),
                    reason_code: code(word)?,
                };
                self.boundaries.step_boundary(Boundary::new(
                    "support.dispute_sweep",
                    "deliver_entry 1",
                    Moment::BeforeSending,
                ));
                self.ports.queue_case(item).await
            }
            "withdraw" => return self.withdraw_item(ctx, &dispute).await,
            "protect" => {
                let step = Protection {
                    step: code(word)?,
                    dispute: id,
                    party: dispute.party()?,
                    movement: dispute.movement()?,
                };
                self.boundaries.step_boundary(Boundary::new(
                    "support.dispute_sweep",
                    "deliver_entry 2",
                    Moment::BeforeSending,
                ));
                self.ports.protect(step).await
            }
            "other_side" => {
                let question = OtherSideQuestion {
                    dispute: id,
                    party: dispute.other_party()?.ok_or(Fault::Damaged("party"))?,
                    movement: dispute.movement()?,
                    amount: dispute.amount()?,
                    at: dispute.moment("movement_ms")?,
                    kind: dispute.kind()?,
                    due_at: dispute.moment("other_due_ms")?,
                };
                self.boundaries.step_boundary(Boundary::new(
                    "support.dispute_sweep",
                    "deliver_entry 3",
                    Moment::BeforeSending,
                ));
                self.ports.ask_other_side(question).await
            }
            "tell" => {
                let settings = self.settings().await?;
                let notice = DisputeNotice {
                    dispute: id,
                    party: dispute.party()?,
                    code: code(word)?,
                    number: dispute.word("number")?.to_owned(),
                    due_at: dispute.moment("due_ms")?,
                    authority: settings.authority,
                };
                self.boundaries.step_boundary(Boundary::new(
                    "support.dispute_sweep",
                    "deliver_entry 4",
                    Moment::BeforeSending,
                ));
                self.ports.tell_party(notice).await
            }
            _ => return Err(Fault::Damaged("kind")),
        };
        Ok(taken.is_some())
    }

    /// An item of many cases is taken back when the last of them is done.
    async fn withdraw_item(&self, ctx: &mut Context, dispute: &DisputeRow) -> Result<bool, Fault> {
        let group = dispute.word("queue_item")?.to_owned();
        if group.starts_with("rate:") {
            let open = ctx
                .read_boxed(|rx| {
                    let group = group.clone();
                    Box::pin(
                        async move { Ok::<_, Fault>(rx.optional::<GroupOpen>((&group,)).await?) },
                    )
                })
                .await?;
            if open.is_none_or(|o| o.0) {
                return Ok(true);
            }
        }
        self.boundaries.step_boundary(Boundary::new(
            "support.dispute_sweep",
            "withdraw_item 1",
            Moment::BeforeSending,
        ));
        Ok(self.ports.withdraw_case(code(&group)?).await.is_some())
    }

    /// SUP-066 and SUP-068: silence of the other side, and a result that is not carried out.
    async fn watch_dates(&self, ctx: &mut Context) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "support.dispute_sweep",
            "watch_dates 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(work(), |tx| {
            Box::pin(async move {
                tx.run::<Silence>(()).await?;
                tx.run::<RaiseExecution>(()).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    async fn close_disputes(&self, ctx: &mut Context) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "support.dispute_sweep",
            "close_disputes 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(work(), |tx| {
            Box::pin(async move {
                tx.run::<CloseDisputes>(()).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

/// The records that a dispute about cash at an agent must hold (SUP-073).
const BOTH_SIDES: [&str; 6] = [
    "approval",
    "customer_device",
    "agent_device",
    "customer_report",
    "agent_report",
    "float_entry",
];

fn both_sides(row: &DisputeRow, found: &[Evidence]) -> Result<bool, Fault> {
    let agent = match row.word("kind")? {
        "no_cash_from_agent" | "cash_wrong_at_agent" => true,
        "wrong_amount" => row.flag("at_agent") == Some(true),
        _ => false,
    };
    Ok(!agent
        || BOTH_SIDES
            .iter()
            .all(|k| found.iter().any(|e| e.kind.as_str() == *k)))
}

fn written(found: &[Evidence]) -> String {
    let items: Vec<Value> = found
        .iter()
        .map(|e| {
            json!({
                "kind": e.kind.as_str(),
                "source": e.source.as_str(),
                "at": e.at.to_string(),
                "reference": e.reference,
            })
        })
        .collect();
    Value::from(items).to_string()
}
