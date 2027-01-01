// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Retention rules and the nightly job (CNS-060 to 065).

use core::future::poll_fn;
use core::task::Poll;
use core::time::Duration;
use kit_flow::{Boundary, Moment};
use std::collections::BTreeSet;

use kit_contract::Admitted;
use kit_db::{Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{ConsentId, Instant};

use crate::fault::{Fault, read};
use crate::hold::staff;
use crate::jobs::alert;
use crate::module::{ConsentModule, cause};
use crate::queries::{
    Claim, CloseRun, HoldGate, HoldItems, ListRuns, OpenRun, Rules, SetRule, Settle,
};
use crate::reads::{page, token};
use crate::{
    Action, Answer, CATEGORIES, ConsentRetentionRun, GetRetentionReportRequest,
    GetRetentionReportResponse, Holders, Item, RetentionRule, op,
};

const PAGE: u32 = 100;

fn later() -> GeneralError {
    GeneralError::DependencyUnavailable {
        after: Duration::from_secs(1),
    }
}

/// One category of one holding module in one run.
struct Part<'a> {
    run: &'a str,
    category: &'a str,
    module: &'a str,
    action: Action,
    before: Instant,
}

/// Starts all the calls at once and waits for every answer.
async fn together(mut calls: Vec<Answer<'_, bool>>) -> Vec<bool> {
    let mut answers: Vec<Option<bool>> = vec![None; calls.len()];
    poll_fn(|context| {
        let mut waiting = false;
        for (call, answer) in calls.iter_mut().zip(&mut answers) {
            if answer.is_none() {
                match call.as_mut().poll(context) {
                    Poll::Ready(done) => *answer = Some(done),
                    Poll::Pending => waiting = true,
                }
            }
        }
        if waiting {
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    })
    .await;
    // Every place is filled; one that were not would count as failed.
    answers.into_iter().map(Option::unwrap_or_default).collect()
}

/// How long a call may run that is made under the lock of the holds. A hold waits for it.
const CALL_TIME: Duration = Duration::from_secs(5);

/// The answer of a call made under the lock of the holds. A call without an answer in time is
/// dropped and counts as not done, so that no hold waits longer (`CNS-063`).
pub(crate) async fn bounded(call: Answer<'_, bool>) -> bool {
    tokio::time::timeout(CALL_TIME, call).await.unwrap_or(false)
}

/// Whether a rule keeps the legal minimum and names what is needed for one (CNS-065).
fn allowed(rule: &RetentionRule) -> bool {
    CATEGORIES.contains(&rule.category.as_str())
        && rule.period_days.is_none_or(|p| p >= rule.minimum_days)
        && (rule.minimum_days == 0 || rule.law.is_some())
}

impl ConsentModule {
    /// Takes the rules that `configuration` has put into force, all or none of them.
    ///
    /// # Errors
    ///
    /// `WLT-0002` for a period below the legal minimum of the country pack or an unknown
    /// category, and an error if the database did not do the work.
    pub async fn publish_retention(
        &self,
        tx: &mut Tx<'_>,
        rules: &[RetentionRule],
    ) -> Result<(), GeneralError> {
        if !rules.iter().all(allowed) {
            return Err(GeneralError::InvalidRequest { field: "period" });
        }
        // A category without a rule in this set has none from now on (CNS-061).
        let missing = CATEGORIES
            .iter()
            .filter(|c| !rules.iter().any(|r| r.category == **c))
            .map(|c| RetentionRule {
                category: (*c).to_owned(),
                period_days: None,
                start_event: None,
                action: None,
                law: None,
                minimum_days: 0,
            });
        // At most one rule for each of the eight categories.
        for rule in rules.iter().cloned().chain(missing) {
            let days = |value: u32| i32::try_from(value).unwrap_or(i32::MAX);
            let params = (
                rule.category.as_str(),
                rule.period_days.map(days),
                rule.start_event.as_deref(),
                rule.action.map(Action::word),
                rule.law.as_deref(),
                days(rule.minimum_days),
            );
            tx.run::<SetRule>(params).await.map_err(|_| later())?;
        }
        Ok(())
    }

    /// Takes the rules of the release in a transaction of its own. The same rules change nothing.
    ///
    /// # Errors
    ///
    /// As [`ConsentModule::publish_retention`].
    pub async fn keep(
        &self,
        ctx: &mut Context,
        rules: &[RetentionRule],
    ) -> Result<(), GeneralError> {
        self.boundaries.step_boundary(Boundary::new(
            "consent.jobs",
            "retention rules",
            Moment::BeforeChange,
        ));
        let done = ctx.transaction_boxed(cause("consent.PublishRetention"), |tx| {
            Box::pin(async move {
                let done = self.publish_retention(tx, rules).await;
                done.map_err(Fault::General)
            })
        });
        done.await.map_err(|fault| match fault {
            Fault::General(error) => error,
            _ => later(),
        })
    }

    fn lease_ms(&self) -> i64 {
        i64::try_from(self.ports.settings().retention_lease.as_millis()).unwrap_or(i64::MAX)
    }

    /// The nightly job: applies every rule to the items whose period has ended. The program
    /// calls it again and again; a run that was stopped goes on once its lease has ended.
    ///
    /// # Errors
    ///
    /// The database did not do the work; what was not done stays to be done.
    pub async fn retain(
        &self,
        ctx: &mut Context,
        holders: &dyn Holders,
    ) -> Result<(), GeneralError> {
        self.nightly(ctx, holders).await.map_err(|_| later())
    }

    async fn nightly(&self, ctx: &mut Context, holders: &dyn Holders) -> Result<(), Fault> {
        let id = RowId::new(ConsentId::new(&*self.clock, &*self.random).to_bytes());
        let lease = self.lease_ms();
        self.boundaries.step_boundary(Boundary::new(
            "consent.retention",
            "nightly 1",
            Moment::BeforeChange,
        ));
        let (run, rules) = ctx
            .transaction_boxed(cause("consent.Retention"), |tx| {
                Box::pin(async move {
                    let opened = tx.optional::<OpenRun>((id, lease)).await?;
                    let (word, run) = opened.ok_or(Fault::Damaged("run"))?;
                    match word.as_str() {
                        "RUN" => {
                            let rules = tx.all::<Rules>(()).await?;
                            Ok::<_, Fault>((Some(run), rules))
                        }
                        "NEW_FAILED" => {
                            // CNS-061, `WLT-1506`: nothing is deleted and staff are told.
                            alert(tx, "retention_incomplete", &run).await?;
                            Ok((None, Vec::new()))
                        }
                        _ => Ok((None, Vec::new())),
                    }
                })
            })
            .await?;
        let Some(run) = run else { return Ok(()) };
        let mut blocked = false;
        for (category, action, before) in &rules {
            let action = Action::of(action).ok_or(Fault::Damaged("action"))?;
            let before = Instant::parse(before).map_err(|_| Fault::Damaged("instant"))?;
            for module in holders.modules(category) {
                let part = Part {
                    run: &run,
                    category,
                    module: &module,
                    action,
                    before,
                };
                blocked |= !self.apply(ctx, holders, &part).await?;
            }
        }
        let run = &run;
        self.boundaries.step_boundary(Boundary::new(
            "consent.retention",
            "nightly 2",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause("consent.Retention"), |tx| {
            Box::pin(async move {
                let state = tx.optional::<CloseRun>((run, blocked)).await?;
                if state.is_some_and(|(state,)| state != "finished") {
                    alert(tx, "retention_failed", run).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Works through one part; false if the module could not say what it holds.
    async fn apply(
        &self,
        ctx: &mut Context,
        holders: &dyn Holders,
        part: &Part<'_>,
    ) -> Result<bool, Fault> {
        // First what a stopped run has left.
        self.batch(ctx, holders, part, &[]).await?;
        let mut after: Option<String> = None;
        loop {
            let found = holders
                .due(
                    part.module,
                    part.category,
                    part.before,
                    after.as_deref(),
                    PAGE,
                )
                .await;
            let Some(items) = found else { return Ok(false) };
            let Some(last) = items.last() else {
                return Ok(true);
            };
            // A module that does not move on would keep the run for ever.
            if after.as_deref().is_some_and(|a| a >= last.id.as_str()) {
                return Ok(false);
            }
            after = Some(last.id.clone());
            self.batch(ctx, holders, part, &items).await?;
        }
    }

    /// Records a page of items and works through what is to be done, a small claim at a time:
    /// each claim looks at the holds again, and all its calls go out together right after, so
    /// no call is made for an item that a hold placed before it covers.
    async fn batch(
        &self,
        ctx: &mut Context,
        holders: &dyn Holders,
        part: &Part<'_>,
        items: &[Item],
    ) -> Result<(), Fault> {
        let items: Vec<serde_json::Value> = items
            .iter()
            .map(|i| {
                serde_json::json!({"id": i.id, "subjects": i.subjects,
                    "startedAt": i.started_at.to_string()})
            })
            .collect();
        let mut items = serde_json::Value::from(items).to_string();
        loop {
            let due = self.claim(ctx, part, &items).await?;
            if due.is_empty() {
                return Ok(());
            }
            "[]".clone_into(&mut items);
            let (done, failed) = self.act_on(ctx, holders, part, &due).await?;
            self.settle(ctx, part, &done, &failed).await?;
        }
    }

    /// Makes the calls of a claim. A hold that is placed meanwhile waits until they are made,
    /// and one that was placed before stops the call for what it covers (`CNS-063`).
    async fn act_on(
        &self,
        ctx: &mut Context,
        holders: &dyn Holders,
        part: &Part<'_>,
        due: &[String],
    ) -> Result<(Vec<String>, Vec<String>), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "consent.retention",
            "act_on 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause("consent.Retention"), |tx| {
            Box::pin(async move {
                tx.optional::<HoldGate>(()).await?;
                let params = (part.run, part.category, part.module, due);
                let held = tx.all::<HoldItems>(params).await?;
                let held: BTreeSet<String> = held.into_iter().map(|(item,)| item).collect();
                let free: Vec<&String> = due.iter().filter(|i| !held.contains(*i)).collect();
                let calls = free
                    .iter()
                    .map(|item| {
                        let call = holders.act(part.module, part.category, part.action, item);
                        let call: Answer<'_, bool> = Box::pin(bounded(call));
                        call
                    })
                    .collect();
                let answers = together(calls).await;
                let (mut done, mut failed) = (Vec::new(), Vec::new());
                for (item, ok) in free.into_iter().zip(answers) {
                    if ok { &mut done } else { &mut failed }.push(item.clone());
                }
                Ok::<_, Fault>((done, failed))
            })
        })
        .await
    }

    /// The next items that no hold covers now, at most `consent.retentionClaim` of them.
    async fn claim(
        &self,
        ctx: &mut Context,
        part: &Part<'_>,
        items: &str,
    ) -> Result<Vec<String>, Fault> {
        let lease = self.lease_ms();
        let limit = self.ports.settings().retention_claim.clamp(1, PAGE);
        let limit = i32::try_from(limit).unwrap_or(1);
        self.boundaries.step_boundary(Boundary::new(
            "consent.retention",
            "claim 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause("consent.Retention"), |tx| {
            Box::pin(async move {
                let params = (part.run, part.category, part.module, items, lease, limit);
                let rows = tx.all::<Claim>(params).await?;
                Ok::<_, Fault>(rows.into_iter().map(|(item,)| item).collect())
            })
        })
        .await
    }

    async fn settle(
        &self,
        ctx: &mut Context,
        part: &Part<'_>,
        done: &[String],
        failed: &[String],
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "consent.retention",
            "settle 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(cause("consent.Retention"), |tx| {
            Box::pin(async move {
                for (ids, outcome) in [(done, "done"), (failed, "failed")] {
                    let ids = ids.to_vec();
                    let params = (part.run, part.category, part.module, &*ids, outcome);
                    tx.run::<Settle>(params).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    pub(crate) async fn runs(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetRetentionReport>,
        request: &GetRetentionReportRequest,
    ) -> Result<GetRetentionReportResponse, Fault> {
        staff(admitted)?;
        let run = request.run_id.as_ref().map(|r| r.as_str().to_owned());
        let after = request.page_token.as_ref().map(|t| t.as_str().to_owned());
        let (size, limit) = page(request.page_size);
        let rows = ctx
            .read_boxed(|rx| {
                let (run, after) = (&run, &after);
                Box::pin(async move {
                    let params = (run.as_deref(), after.as_deref(), limit);
                    Ok::<_, Fault>(rx.all::<ListRuns>(params).await?)
                })
            })
            .await?;
        let runs = rows
            .iter()
            .take(size)
            .map(|(row,)| read(row))
            .collect::<Result<Vec<ConsentRetentionRun>, _>>()?;
        let last = runs.last().filter(|_| rows.len() > size);
        Ok(GetRetentionReportResponse {
            next_page_token: last.map(|r| token(r.id.as_str())).transpose()?,
            runs,
            as_of: self.clock.now(),
        })
    }
}
