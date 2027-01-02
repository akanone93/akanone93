// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The runs of saving rules (`SAV-003..009`). A run is planned once for its rule and period,
//! claimed in the database (one unfinished run for each source wallet) and sent under a key of
//! its own. After an unknown answer `movement` is asked for the outcome under that key before
//! anything is sent again.

use jiff::ToSpan;
use jiff::civil::Date;
use kit_contract::Refusal;
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, WalletId};
use kit_money::Money;
use serde::Deserialize;
use serde_json::json;

use crate::common::{date, read_row, rid, row};
use crate::fault::{Fault, refusal};
use crate::ports::{MoveKind, Moved, Outside, Transfer, WalletRole};
use crate::queries::{
    ClaimRun, FinishRun, NoteIncome, NotePayment, NoteReturn, OpenRuns, PlanRoundups, PlanRuns,
    PlannedRules, SendRun,
};
use crate::rules::{Rule, reason_code, uuid_text};
use crate::tell::{SavingsEvent, tell, whose};
use crate::{SavingsError, SavingsModule, SavingsRulePaused, SavingsRuleSkipped};

/// A completed payment of a wallet, or money that has come in.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    /// The movement.
    pub movement: MovementId,
    /// The wallet that paid or received.
    pub wallet: WalletId,
    /// The amount.
    pub amount: Money,
}

/// Where incoming money is from. Only money from outside the own wallets and pots counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IncomeOrigin {
    /// From another person or institution.
    Outside,
    /// An own transfer.
    Own,
    /// A returned payment or a refund.
    Return,
    /// A reversal.
    Reversal,
}

#[derive(Deserialize)]
struct Open {
    rule: String,
    key: String,
    state: String,
    amount: Option<i64>,
    sent: bool,
}

/// How a run ends.
#[derive(Clone, Copy)]
enum End {
    Done(MovementId),
    Skipped(&'static str),
    Failed,
    /// A stop order held it back: told, and no failure of the rule.
    Stopped,
}

impl<O: Outside> SavingsModule<O> {
    /// A completed payment of a wallet: round-up rules note the difference (`SAV-004`).
    ///
    /// # Errors
    /// The general refusal if the database cannot answer; the event is delivered again.
    pub async fn payment_completed(
        &self,
        ctx: &mut Context,
        paid: Seen,
    ) -> Result<(), Refusal<SavingsError>> {
        let today = self.outside.today().to_string();
        self.boundaries
            .step_boundary(Boundary::new("Payment", "note", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("savings.Payment"), |tx| {
            let today = &today;
            Box::pin(async move {
                let params = (
                    rid!(paid.movement),
                    rid!(paid.wallet),
                    paid.amount.minor_units(),
                    &**today,
                );
                tx.optional::<NotePayment>(params).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
        .map_err(refusal)
    }

    /// A payment was returned or reversed: its difference is left out if not yet collected.
    ///
    /// # Errors
    /// The general refusal if the database cannot answer; the event is delivered again.
    pub async fn payment_returned(
        &self,
        ctx: &mut Context,
        movement: MovementId,
    ) -> Result<(), Refusal<SavingsError>> {
        self.boundaries
            .step_boundary(Boundary::new("Payment", "return", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("savings.Payment"), |tx| {
            Box::pin(async move {
                tx.optional::<NoteReturn>((rid!(movement),)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
        .map_err(refusal)
    }

    /// Money came in: income-share rules plan their run for it, once (`SAV-005`).
    ///
    /// # Errors
    /// The general refusal if the database cannot answer; the event is delivered again.
    pub async fn money_received(
        &self,
        ctx: &mut Context,
        came: Seen,
        origin: IncomeOrigin,
    ) -> Result<(), Refusal<SavingsError>> {
        if origin != IncomeOrigin::Outside {
            return Ok(());
        }
        let today = self.outside.today().to_string();
        self.boundaries
            .step_boundary(Boundary::new("Income", "note", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("savings.Income"), |tx| {
            let today = &today;
            Box::pin(async move {
                let params = (
                    rid!(came.movement),
                    rid!(came.wallet),
                    came.amount.minor_units(),
                    &**today,
                );
                tx.optional::<NoteIncome>(params).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
        .map_err(refusal)
    }

    /// The job of the rules: plans what is due, carries out the open runs and ends the
    /// mandates that are no longer needed. It may run at any time and on every program.
    ///
    /// # Errors
    /// The general refusal if the database cannot answer. A run without a clear answer stays
    /// open for the next call.
    pub async fn run_rules(&self, ctx: &mut Context) -> Result<(), Refusal<SavingsError>> {
        let work = async {
            self.plan_due(ctx).await?;
            self.carry_open(ctx).await?;
            self.drop_mandates(ctx).await
        };
        work.await.map_err(refusal)
    }

    async fn plan_due(&self, ctx: &mut Context) -> Result<(), Fault> {
        let today = self.outside.today();
        let ended = self.month_end(today)?;
        let mut after: Option<RowId> = None;
        loop {
            let rows = ctx
                .read_boxed(|rx| {
                    Box::pin(async move { Ok::<_, Fault>(rx.all::<PlannedRules>((after,)).await?) })
                })
                .await?;
            let mut due = Vec::new();
            for (text,) in &rows {
                let rule: Rule = read_row(text)?;
                after = Some(rule.row_id()?);
                if let Some(key) = period_key(&rule, today, ended)? {
                    due.push(json!({"rule": rule.id, "key": key}));
                }
            }
            self.plan(ctx, json!(due).to_string(), today).await?;
            if rows.len() < 500 {
                return Ok(());
            }
        }
    }

    async fn plan(&self, ctx: &mut Context, due: String, today: Date) -> Result<(), Fault> {
        let today = today.to_string();
        self.boundaries
            .step_boundary(Boundary::new("Rules", "plan", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("savings.Rules"), |tx| {
            let (due, today) = (&due, &today);
            Box::pin(async move {
                tx.optional::<PlanRuns>((&**due, &**today)).await?;
                tx.optional::<PlanRoundups>((&**today,)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// The last business date of the month before this date.
    fn month_end(&self, today: Date) -> Result<Date, Fault> {
        let mut day = today
            .first_of_month()
            .yesterday()
            .map_err(|_| Fault::Damaged)?;
        for _ in 0..31 {
            if self.outside.business_day(day) {
                return Ok(day);
            }
            day = day.yesterday().map_err(|_| Fault::Damaged)?;
        }
        Err(Fault::Damaged)
    }

    async fn carry_open(&self, ctx: &mut Context) -> Result<(), Fault> {
        let rows = ctx
            .read_boxed(|rx| Box::pin(async move { Ok::<_, Fault>(rx.all::<OpenRuns>(()).await?) }))
            .await?;
        for (text,) in &rows {
            let run: Open = read_row(text)?;
            let id = row(&run.rule).ok_or(Fault::Damaged)?;
            if run.state == "due" && !self.claim(ctx, id, &run.key).await? {
                continue;
            }
            if let Err(other) = self.carry(ctx, id, &run).await
                && !matches!(other, Fault::Unanswered)
            {
                return Err(other);
            }
        }
        Ok(())
    }

    async fn claim(&self, ctx: &mut Context, rule: RowId, key: &str) -> Result<bool, Fault> {
        self.boundaries
            .step_boundary(Boundary::new("Rules", "claim", Moment::BeforeChange));
        let word = ctx
            .transaction_boxed(Cause::operation("savings.Rules"), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<ClaimRun>((rule, key)).await?) })
            })
            .await?;
        Ok(word.is_some_and(|(word,)| word == "CLAIMED"))
    }

    /// Carries out one claimed run.
    async fn carry(&self, ctx: &mut Context, id: RowId, run: &Open) -> Result<(), Fault> {
        let rule = self.rule(ctx, id).await?;
        let key = format!("rule:{}:{}", uuid_text(*id.as_bytes()), run.key);
        if run.sent {
            match self.outside.outcome(&key).await? {
                Some(Moved::Done(movement)) => {
                    return self.finish(ctx, &rule, &run.key, End::Done(movement)).await;
                }
                Some(Moved::Refused) => {
                    return self.finish(ctx, &rule, &run.key, End::Failed).await;
                }
                Some(Moved::Stopped) => {
                    return self.finish(ctx, &rule, &run.key, End::Stopped).await;
                }
                None => {}
            }
        }
        let transfer = match self.check_run(ctx, &rule, run, key).await? {
            Ok(transfer) => transfer,
            Err(reason) => {
                return self
                    .finish(ctx, &rule, &run.key, End::Skipped(reason))
                    .await;
            }
        };
        let units = transfer.amount.minor_units();
        self.boundaries
            .step_boundary(Boundary::new("Rules", "send_run", Moment::BeforeChange));
        let word = ctx
            .transaction_boxed(Cause::operation("savings.Rules"), |tx| {
                let period = &run.key;
                Box::pin(async move {
                    Ok::<_, Fault>(tx.optional::<SendRun>((id, &**period, units)).await?)
                })
            })
            .await?;
        match word.ok_or(Fault::Damaged)?.0.as_str() {
            "SEND" => {}
            "LIMIT" => {
                return self
                    .finish(ctx, &rule, &run.key, End::Skipped("limit"))
                    .await;
            }
            _ => {
                return self
                    .finish(ctx, &rule, &run.key, End::Skipped("rule"))
                    .await;
            }
        }
        self.boundaries
            .step_boundary(Boundary::new("Rules", "submit", Moment::BeforeSending));
        let moved = self.outside.submit(&transfer).await?;
        self.boundaries
            .step_boundary(Boundary::new("Rules", "submit", Moment::BeforeStoring));
        let end = match moved {
            Moved::Done(movement) => End::Done(movement),
            Moved::Refused => End::Failed,
            Moved::Stopped => End::Stopped,
        };
        self.finish(ctx, &rule, &run.key, end).await
    }

    /// The movement of a run as things stand now, or why it is skipped wholly (`SAV-008`).
    async fn check_run(
        &self,
        ctx: &mut Context,
        rule: &Rule,
        run: &Open,
        key: String,
    ) -> Result<Result<Transfer, &'static str>, Fault> {
        if rule.state != "active" {
            return Ok(Err("rule"));
        }
        let goal_id = rule.goal()?;
        let goal = self.seen(ctx, goal_id).await?;
        let (actor, owner) = (rule.actor()?, goal.owner()?);
        let holds = match goal.controller()? {
            Some(guardian) => guardian == actor && self.outside.may_act(actor, owner).await?,
            None => actor == owner,
        };
        if !holds || goal.state == "closed" {
            return Ok(Err("goal"));
        }
        let source_id = rule.source()?;
        let Some(source) = self.outside.wallet(source_id).await? else {
            return Ok(Err("source"));
        };
        let theirs = source.owner == owner || source.owner == actor;
        if !theirs || source.role != WalletRole::Own || source.currency.code() != goal.currency {
            return Ok(Err("source"));
        }
        let available = source.available.minor_units();
        let amount = if let Some(amount) = run.amount.or(rule.amount) {
            amount
        } else {
            let surplus = available.saturating_sub(rule.threshold.ok_or(Fault::Damaged)?);
            surplus.min(rule.max_per_run)
        };
        if amount <= 0 {
            return Ok(Err("nothing"));
        }
        if available
            .checked_sub(amount)
            .is_none_or(|rest| rest < goal.floor)
        {
            return Ok(Err("floor"));
        }
        let zero = goal.money(0)?;
        Ok(Ok(Transfer {
            key,
            kind: MoveKind::Contribution,
            from: Some(source_id),
            to: Some(goal.pot()?),
            object: goal_id,
            group: None,
            amount: goal.money(amount)?,
            interest: zero,
            tax: zero,
        }))
    }

    /// Ends a run once, counts failures and tells of a skip or a pause (`SAV-009`).
    async fn finish(
        &self,
        ctx: &mut Context,
        rule: &Rule,
        period: &str,
        end: End,
    ) -> Result<(), Fault> {
        let limit = i64::from(self.outside.settings().rule_failure_limit);
        let (result, reason, movement) = match end {
            End::Done(movement) => ("done", None, Some(rid!(movement))),
            End::Skipped(reason) => ("skipped", Some(reason), None),
            End::Failed => ("failed", Some("refused"), None),
            End::Stopped => ("failed", Some("stopped"), None),
        };
        let id = rule.row_id()?;
        let subject = rule.goal()?;
        let rule_id = kit_contract::UuidText::parse(&rule.id).map_err(|_| Fault::Damaged)?;
        self.boundaries
            .step_boundary(Boundary::new("Rules", "finish", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("savings.Rules"), |tx| {
            let rule_id = rule_id.clone();
            Box::pin(async move {
                let params = (id, period, result, reason, movement, limit);
                let word = tx.optional::<FinishRun>(params).await?;
                let word = word.ok_or(Fault::Damaged)?.0;
                let Some(reason) = reason.filter(|_| word != "NONE") else {
                    return Ok(());
                };
                let reason = reason_code(reason)?;
                // A run that a stop held back did not happen, and is told as such.
                if result == "skipped" || reason.as_str() == "stopped" {
                    let skipped = SavingsRuleSkipped {
                        party_ids: whose(tx, rid!(subject)).await?,
                        rule_id: rule_id.clone(),
                        reason: reason.clone(),
                    };
                    tell(tx, subject, SavingsEvent::RuleSkipped(skipped)).await?;
                }
                if word == "PAUSED" {
                    let paused = SavingsRulePaused {
                        party_ids: whose(tx, rid!(subject)).await?,
                        rule_id,
                        reason,
                    };
                    tell(tx, subject, SavingsEvent::RulePaused(paused)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }
}

/// The key of the period for which a planned rule is due today (`SAV-003`, `SAV-006`): none
/// where its day has not come or had passed before the rule was made.
pub(crate) fn period_key(
    rule: &Rule,
    today: Date,
    month_end: Date,
) -> Result<Option<String>, Fault> {
    let start = date(&rule.start_date)?;
    if rule.kind == "month_end_surplus" {
        let due = start <= month_end && month_end < today;
        return Ok(due.then(|| format!("e{}", month_end.strftime("%Y-%m"))));
    }
    let day = i8::try_from(rule.day.unwrap_or(1)).map_err(|_| Fault::Damaged)?;
    let (due, key) = match rule.period.as_deref() {
        Some("daily") => (today, format!("d{today}")),
        Some("weekly") => {
            let back = today.weekday().to_monday_one_offset();
            let shift = i64::from(day.saturating_sub(back));
            let due = today
                .checked_add(shift.days())
                .map_err(|_| Fault::Damaged)?;
            let week = today.iso_week_date();
            (due, format!("w{}-{:02}", week.year(), week.week()))
        }
        Some("monthly") => {
            let in_month = day.min(today.days_in_month());
            let due = Date::new(today.year(), today.month(), in_month);
            let due = due.map_err(|_| Fault::Damaged)?;
            (due, format!("m{}", today.strftime("%Y-%m")))
        }
        _ => return Err(Fault::Damaged),
    };
    Ok((due <= today && start <= due).then_some(key))
}
