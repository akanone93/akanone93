// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the upkeep tells and releases: the deposit of an ended record, the reminder of the
//! training and the notice that a class narrows (AGT-006, AGT-009, AGT-013). Each may run again,
//! and one record without an answer does not hold back the others.

use kit_db::{At, Cause, Context};
use kit_flow::{Boundary, Moment};

use crate::core::read_id;
use crate::fault::{DAMAGED, Fault};
use crate::queries::{DepositReturned, HeldDeposits, Reminded, ToTell, Told, TrainingDue};
use crate::{AgentModule, Notice, Outside, Purpose, Values};

fn list(items: impl Iterator<Item = String>) -> String {
    items.collect::<Vec<_>>().join(",")
}

impl<O: Outside> AgentModule<O> {
    /// Lifts the restriction of the deposit of a record that ends and owes nothing. The module
    /// pays nothing itself: the owner takes the money by an ordinary movement.
    pub(crate) async fn return_deposits(&self, ctx: &mut Context, page: i64) -> Result<(), Fault> {
        let (mut after, mut failed) = (0, None);
        loop {
            let held = ctx
                .read_boxed(|tx| {
                    Box::pin(
                        async move { Ok::<_, Fault>(tx.all::<HeldDeposits>((after, page)).await?) },
                    )
                })
                .await?;
            let Some((last, _, _)) = held.last() else {
                return failed.map_or(Ok(()), Err);
            };
            after = *last;
            for (row, party, wallet) in &held {
                if let Err(fault) = self.release(ctx, *row, party, wallet).await {
                    failed = Some(fault);
                }
            }
        }
    }

    async fn release(
        &self,
        ctx: &mut Context,
        row: i64,
        party: &str,
        wallet: &str,
    ) -> Result<(), Fault> {
        if self.outside.owes(read_id(party)?).await? {
            return Ok(());
        }
        let wallet = read_id(wallet)?;
        self.boundaries.step_boundary(Boundary::new(
            "agent.Tend",
            "release",
            Moment::BeforeSending,
        ));
        self.outside
            .restrict(wallet, Purpose::Deposit, false)
            .await?;
        self.boundaries
            .step_boundary(Boundary::new("agent.Tend", "release", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("agent.Tend"), |tx| {
            Box::pin(
                async move { Ok::<_, Fault>(tx.run::<DepositReturned>((row,)).await.map(|_| ())?) },
            )
        })
        .await
    }

    /// Reminds once for each due date, `agent.trainingReminder` before it (AGT-006).
    pub(crate) async fn remind_training(
        &self,
        ctx: &mut Context,
        values: &Values,
        page: i64,
    ) -> Result<(), Fault> {
        let before = values.training_reminder_seconds;
        let (mut after, mut failed) = (0, None);
        loop {
            let due = ctx
                .read_boxed(|tx| {
                    Box::pin(async move {
                        Ok::<_, Fault>(tx.all::<TrainingDue>((after, before, page)).await?)
                    })
                })
                .await?;
            let Some((last, _, _)) = due.last() else {
                return failed.map_or(Ok(()), Err);
            };
            after = *last;
            let mut sent = Vec::new();
            for (row, party, At(due)) in &due {
                let party = read_id(party)?;
                self.boundaries.step_boundary(Boundary::new(
                    "agent.Tend",
                    "remind",
                    Moment::BeforeSending,
                ));
                match self
                    .outside
                    .notify(party, Notice::TrainingDue { due: *due })
                    .await
                {
                    Ok(()) => sent.push((*row, due.unix_millis())),
                    Err(unanswered) => failed = Some(unanswered.into()),
                }
            }
            let rows = list(sent.iter().map(|s| s.0.to_string()));
            let dates = list(sent.iter().map(|s| s.1.to_string()));
            self.boundaries.step_boundary(Boundary::new(
                "agent.Tend",
                "remind",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("agent.Tend"), |tx| {
                let (rows, dates) = (&rows, &dates);
                Box::pin(async move {
                    Ok::<_, Fault>(tx.run::<Reminded>((rows, dates)).await.map(|_| ())?)
                })
            })
            .await?;
        }
    }

    /// Tells each agent of a class that narrows, once. The notice time starts with it
    /// (AGT-013).
    pub(crate) async fn tell_narrowings(
        &self,
        ctx: &mut Context,
        values: &Values,
        page: i64,
    ) -> Result<(), Fault> {
        if values.narrowings.iter().any(|n| n.class_code.contains(',')) {
            return Err(DAMAGED);
        }
        let codes = list(values.narrowings.iter().map(|n| n.class_code.clone()));
        let froms = list(
            values
                .narrowings
                .iter()
                .map(|n| n.from.unix_millis().to_string()),
        );
        let (mut after, mut failed) = (0, None);
        loop {
            let waiting = ctx
                .read_boxed(|tx| {
                    let (codes, froms) = (&codes, &froms);
                    Box::pin(async move {
                        let params = (codes.as_str(), froms.as_str(), after, page);
                        Ok::<_, Fault>(tx.all::<ToTell>(params).await?)
                    })
                })
                .await?;
            let Some((last, ..)) = waiting.last() else {
                return failed.map_or(Ok(()), Err);
            };
            after = *last;
            let mut sent = Vec::new();
            for (row, party, class, At(from)) in &waiting {
                let party = read_id(party)?;
                self.boundaries.step_boundary(Boundary::new(
                    "agent.Tend",
                    "narrow",
                    Moment::BeforeSending,
                ));
                let notice = Notice::ClassNarrows { from: *from };
                match self.outside.notify(party, notice).await {
                    Ok(()) => sent.push((*row, class.clone(), from.unix_millis())),
                    Err(unanswered) => failed = Some(unanswered.into()),
                }
            }
            let rows = list(sent.iter().map(|s| s.0.to_string()));
            let classes = list(sent.iter().map(|s| s.1.clone()));
            let dates = list(sent.iter().map(|s| s.2.to_string()));
            self.boundaries.step_boundary(Boundary::new(
                "agent.Tend",
                "narrow",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("agent.Tend"), |tx| {
                let params = (&rows, &classes, &dates);
                Box::pin(async move {
                    let (rows, classes, dates) = params;
                    let params = (rows.as_str(), classes.as_str(), dates.as_str());
                    Ok::<_, Fault>(tx.run::<Told>(params).await.map(|_| ())?)
                })
            })
            .await?;
        }
    }
}
