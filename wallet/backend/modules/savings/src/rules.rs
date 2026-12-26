// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Saving rules and their standing approvals (`SAV-002`). A raise, a new rule and a resumption
//! are approved, and so is ending (W-0023); pausing and lowering need only a session. The mandate is put at
//! `movement` before the rule may run, and ended there once the rule no longer needs it.

use kit_contract::{Admitted, Approval, Code, UuidText};
use kit_db::{Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, Random, SavingsId, WalletId};
use kit_money::{Money, Ppm};
use serde::Deserialize;
use serde_json::json;

use crate::common::{Once, id, read_row, rid, row};
use crate::fault::{Fault, NOT_FOUND};
use crate::goals::Goal;
use crate::ports::{Mandate, Outside, WalletRole};
use crate::queries::{
    ApplyRule, EndRules, MandateEnded, PlanMandate, RetireMandates, RuleById, RulesOf,
};
use crate::{
    EndRuleRequest, EndRuleResponse, PutRuleRequest, PutRuleResponse, SavingsModule, SavingsRule,
    SavingsRuleKind, SavingsRulePeriod, SavingsRuleState, op,
};

/// A rule as the database holds it, with the currency of its goal.
#[derive(Clone, Deserialize)]
pub(crate) struct Rule {
    pub(crate) id: String,
    pub(crate) goal_id: String,
    pub(crate) actor: String,
    pub(crate) source_wallet: String,
    pub(crate) kind: String,
    pub(crate) period: Option<String>,
    pub(crate) day: Option<u32>,
    pub(crate) amount: Option<i64>,
    share_ppm: Option<i32>,
    pub(crate) threshold: Option<i64>,
    rounding_unit: Option<i64>,
    pub(crate) max_per_run: i64,
    max_per_month: i64,
    approval_id: String,
    pub(crate) state: String,
    pub(crate) start_date: String,
    currency: String,
}

impl Rule {
    pub(crate) fn row_id(&self) -> Result<RowId, Fault> {
        row(&self.id).ok_or(Fault::Damaged)
    }

    pub(crate) fn goal(&self) -> Result<SavingsId, Fault> {
        id!(SavingsId, &self.goal_id)
    }

    pub(crate) fn actor(&self) -> Result<PartyId, Fault> {
        id!(PartyId, &self.actor)
    }

    pub(crate) fn source(&self) -> Result<WalletId, Fault> {
        id!(WalletId, &self.source_wallet)
    }

    fn money(&self, units: i64) -> Result<Money, Fault> {
        let currency = kit_money::Currency::parse(&self.currency).map_err(|_| Fault::Damaged)?;
        Ok(Money::new(currency, units))
    }

    pub(crate) fn shown(&self) -> Result<SavingsRule, Fault> {
        let money = |units: Option<i64>| units.map(|u| self.money(u)).transpose();
        let share = self.share_ppm.map(Ppm::new).transpose();
        Ok(SavingsRule {
            id: UuidText::parse(&self.id).map_err(|_| Fault::Damaged)?,
            goal_id: self.goal()?,
            source_wallet_id: self.source()?,
            kind: kind_of(&self.kind)?,
            amount: money(self.amount)?,
            share: share.map_err(|_| Fault::Damaged)?,
            period: self.period.as_deref().map(period_of).transpose()?,
            day: self.day,
            threshold: money(self.threshold)?,
            rounding_unit: money(self.rounding_unit)?,
            max_per_run: self.money(self.max_per_run)?,
            max_per_month: self.money(self.max_per_month)?,
            approval_id: Some(id!(kit_ids::ApprovalId, &self.approval_id)?),
            state: match self.state.as_str() {
                "active" => SavingsRuleState::Active,
                "paused" => SavingsRuleState::Paused,
                "ended" => SavingsRuleState::Ended,
                _ => return Err(Fault::Damaged),
            },
        })
    }

    /// Whether the request would move more or otherwise than what was approved, or resumes.
    fn raised_by(&self, want: &Shape, paused: bool) -> bool {
        want.per_run > self.max_per_run
            || want.per_month > self.max_per_month
            || (want.period, want.day, want.amount)
                != (self.period.as_deref(), self.day, self.amount)
            || (want.share, want.threshold, want.unit)
                != (self.share_ppm, self.threshold, self.rounding_unit)
            || self.state == "paused" && !paused
    }
}

fn kind_of(word: &str) -> Result<SavingsRuleKind, Fault> {
    match word {
        "fixed_plan" => Ok(SavingsRuleKind::FixedPlan),
        "round_up" => Ok(SavingsRuleKind::RoundUp),
        "income_share" => Ok(SavingsRuleKind::IncomeShare),
        "month_end_surplus" => Ok(SavingsRuleKind::MonthEndSurplus),
        _ => Err(Fault::Damaged),
    }
}

fn period_of(word: &str) -> Result<SavingsRulePeriod, Fault> {
    match word {
        "daily" => Ok(SavingsRulePeriod::Daily),
        "weekly" => Ok(SavingsRulePeriod::Weekly),
        "monthly" => Ok(SavingsRulePeriod::Monthly),
        _ => Err(Fault::Damaged),
    }
}

/// What a request asks a rule to be, checked for its kind.
struct Shape {
    kind: &'static str,
    period: Option<&'static str>,
    day: Option<u32>,
    amount: Option<i64>,
    share: Option<i32>,
    threshold: Option<i64>,
    unit: Option<i64>,
    per_run: i64,
    per_month: i64,
}

fn shape(request: &PutRuleRequest, currency: &str) -> Result<Shape, Fault> {
    let invalid = || Fault::General(GeneralError::NotAllowed);
    let units = |money: Money, least: i64| {
        let fits = money.currency().code() == currency && money.minor_units() >= least;
        fits.then(|| money.minor_units()).ok_or_else(invalid)
    };
    let kind = match request.kind {
        SavingsRuleKind::FixedPlan => "fixed_plan",
        SavingsRuleKind::RoundUp => "round_up",
        SavingsRuleKind::IncomeShare => "income_share",
        SavingsRuleKind::MonthEndSurplus => "month_end_surplus",
    };
    let period = request.period.map(|p| match p {
        SavingsRulePeriod::Daily => "daily",
        SavingsRulePeriod::Weekly => "weekly",
        SavingsRulePeriod::Monthly => "monthly",
    });
    let shape = Shape {
        kind,
        period,
        day: request.day,
        amount: request.amount.map(|m| units(m, 1)).transpose()?,
        share: request.share.map(Ppm::parts),
        threshold: request.threshold.map(|m| units(m, 0)).transpose()?,
        unit: request.rounding_unit.map(|m| units(m, 1)).transpose()?,
        per_run: units(request.max_per_run, 1)?,
        per_month: units(request.max_per_month, 1)?,
    };
    let fixed = kind == "fixed_plan";
    let days = match shape.period {
        Some("weekly") => Some(1..=7),
        Some("monthly") => Some(1..=31),
        _ => None,
    };
    let day_fits = match (days, shape.day) {
        (Some(range), Some(day)) => range.contains(&day),
        (None, None) => true,
        _ => false,
    };
    let fits = shape.amount.is_some() == fixed
        && shape.period.is_some() == fixed
        && day_fits
        && shape.share.is_some() == (kind == "income_share")
        && shape.share.is_none_or(|s| (1..=1_000_000).contains(&s))
        && shape.threshold.is_some() == (kind == "month_end_surplus")
        && shape.unit.is_some() == (kind == "round_up")
        && shape.per_month >= shape.per_run
        && shape.amount.is_none_or(|a| a <= shape.per_run);
    fits.then_some(shape).ok_or_else(invalid)
}

/// The approved standing instruction of a request.
#[derive(Clone, Copy)]
struct Approved {
    mandate: RowId,
    rule: RowId,
    approval: RowId,
}

impl<O: Outside> SavingsModule<O> {
    pub(crate) async fn rule(&self, ctx: &mut Context, rule: RowId) -> Result<Rule, Fault> {
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<RuleById>((rule,)).await?) })
            })
            .await?;
        read_row(&found.ok_or(NOT_FOUND)?.0)
    }

    pub(crate) async fn rules_of(
        &self,
        ctx: &mut Context,
        goal: SavingsId,
    ) -> Result<Vec<SavingsRule>, Fault> {
        let goal = rid!(goal);
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<RulesOf>((goal,)).await?) })
            })
            .await?;
        rows.iter()
            .map(|(text,)| read_row::<Rule>(text)?.shown())
            .collect()
    }

    pub(crate) async fn put_rule_flow(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PutRule>,
        once: &Once,
        party: PartyId,
        request: PutRuleRequest,
    ) -> Result<PutRuleResponse, Fault> {
        let goal = self.mine(ctx, request.goal_id, party).await?;
        if goal.state == "closed" {
            return Err(NOT_FOUND);
        }
        self.own_source(&goal, party, request.source_wallet_id)
            .await?;
        let want = shape(&request, &goal.currency)?;
        let named = request.rule_id.as_ref().map(ToString::to_string);
        let existing = match &named {
            Some(name) => Some(self.rule(ctx, row(name).ok_or(NOT_FOUND)?).await?),
            None => None,
        };
        if let Some(rule) = &existing {
            let same = rule.goal()? == request.goal_id
                && rule.actor()? == party
                && rule.source()? == request.source_wallet_id
                && rule.kind == want.kind
                && rule.state != "ended";
            if !same {
                return Err(NOT_FOUND);
            }
        }
        let raised = existing
            .as_ref()
            .is_none_or(|rule| rule.raised_by(&want, request.paused));
        let id = existing.as_ref().map(Rule::row_id).transpose()?;
        let approved = if raised {
            admitted.demand(&[Approval::Approve])?;
            let approved = admitted.evidence().approval();
            let approval = approved.ok_or(GeneralError::ApprovalRequired)?.id();
            let approval = RowId::new(approval.to_bytes());
            Some(
                self.mandate(ctx, once, party, &request, id, approval)
                    .await?,
            )
        } else {
            None
        };
        let rule = match approved {
            Some(a) => a.rule,
            None => id.ok_or(Fault::Damaged)?,
        };
        let answer = self
            .apply_rule(ctx, once, party, &request, &want, rule, approved)
            .await?;
        self.drop_mandates(ctx).await?;
        Ok(answer)
    }

    /// Ends one rule for good, with its mandate and its runs that were not sent.
    pub(crate) async fn end_rule_flow(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::EndRule>,
        once: &Once,
        party: PartyId,
        request: EndRuleRequest,
    ) -> Result<EndRuleResponse, Fault> {
        let id = row(&request.rule_id.to_string()).ok_or(NOT_FOUND)?;
        let rule = self.rule(ctx, id).await?;
        let goal = rule.goal()?;
        self.mine(ctx, goal, party).await?;
        if rule.state == "ended" {
            return Err(NOT_FOUND);
        }
        admitted.demand(&[Approval::Approve])?;
        self.boundaries
            .step_boundary(Boundary::new("EndRule", "end_rule", Moment::BeforeChange));
        let answer = ctx
            .transaction_boxed(Cause::operation("savings.EndRule"), |tx| {
                Box::pin(async move {
                    if let Some(first) = once.first(tx).await? {
                        return Ok(first);
                    }
                    tx.optional::<EndRules>((rid!(goal), Some(id))).await?;
                    let stored = tx.optional::<crate::queries::RuleInTx>((id,)).await?;
                    let answer = EndRuleResponse {
                        rule: read_row::<Rule>(&stored.ok_or(Fault::Damaged)?.0)?.shown()?,
                    };
                    once.keep(tx, &answer).await?;
                    Ok::<_, Fault>(answer)
                })
            })
            .await?;
        self.drop_mandates(ctx).await?;
        Ok(answer)
    }

    /// Money is saved only from a wallet of the person who approves or of the holder.
    async fn own_source(&self, goal: &Goal, party: PartyId, wallet: WalletId) -> Result<(), Fault> {
        let source = self.facts(wallet).await?;
        let theirs = source.owner == party || source.owner == goal.owner()?;
        if !theirs || source.role != WalletRole::Own {
            return Err(NOT_FOUND);
        }
        if source.currency.code() != goal.currency {
            return Err(GeneralError::NotAllowed.into());
        }
        Ok(())
    }

    /// Stores what is about to be asked for, then puts the mandate at `movement`.
    async fn mandate(
        &self,
        ctx: &mut Context,
        once: &Once,
        party: PartyId,
        request: &PutRuleRequest,
        rule: Option<RowId>,
        approval: RowId,
    ) -> Result<Approved, Fault> {
        let fresh = fresh_id(&*self.clock, &*self.random);
        let key = once.request_key();
        self.boundaries.step_boundary(Boundary::new(
            "PutRule",
            "plan_mandate",
            Moment::BeforeChange,
        ));
        let planned = ctx
            .transaction_boxed(Cause::operation("savings.PutRule"), |tx| {
                let key = &key;
                Box::pin(async move {
                    let params = (fresh, rule, &**key, &*once.content);
                    Ok::<_, Fault>(tx.optional::<PlanMandate>(params).await?)
                })
            })
            .await?;
        let (planned,) = planned.ok_or(Fault::Damaged)?;
        if planned == "OTHER" {
            return Err(GeneralError::KeyReused.into());
        }
        let (mandate, rule) = planned.split_once(' ').ok_or(Fault::Damaged)?;
        let approved = Approved {
            mandate: row(mandate).ok_or(Fault::Damaged)?,
            rule: row(rule).ok_or(Fault::Damaged)?,
            approval,
        };
        self.boundaries.step_boundary(Boundary::new(
            "PutRule",
            "put_mandate",
            Moment::BeforeSending,
        ));
        let put = self
            .outside
            .put_mandate(&Mandate {
                id: *approved.mandate.as_bytes(),
                party,
                source: request.source_wallet_id,
                goal: request.goal_id,
                most: request.max_per_run,
            })
            .await?;
        if !put {
            return Err(GeneralError::NotAllowed.into());
        }
        Ok(approved)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the parts of one checked request"
    )]
    async fn apply_rule(
        &self,
        ctx: &mut Context,
        once: &Once,
        party: PartyId,
        request: &PutRuleRequest,
        want: &Shape,
        rule: RowId,
        approved: Option<Approved>,
    ) -> Result<PutRuleResponse, Fault> {
        let text = |id: RowId| uuid_text(*id.as_bytes());
        let wanted = json!({
            "id": text(rule), "goal_id": text(rid!(request.goal_id)), "actor": text(rid!(party)),
            "source_wallet": text(rid!(request.source_wallet_id)), "kind": want.kind,
            "period": want.period, "day": want.day, "amount": want.amount,
            "share_ppm": want.share, "threshold": want.threshold, "rounding_unit": want.unit,
            "max_per_run": want.per_run, "max_per_month": want.per_month,
            "approval_id": approved.map(|a| text(a.approval)),
            "mandate_id": approved.map(|a| text(a.mandate)),
            "state": if request.paused { "paused" } else { "active" },
            "start_date": self.outside.today().to_string(),
        })
        .to_string();
        self.boundaries
            .step_boundary(Boundary::new("PutRule", "apply_rule", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("savings.PutRule"), |tx| {
            let wanted = &wanted;
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok(first);
                }
                match tx.optional::<ApplyRule>((&**wanted,)).await? {
                    Some((word,)) if word == "DONE" => {}
                    Some((word,)) if word == "GONE" => return Err(NOT_FOUND),
                    Some((word,)) if word == "APPROVAL" => {
                        return Err(GeneralError::ApprovalRequired.into());
                    }
                    _ => return Err(Fault::Damaged),
                }
                let stored = tx.optional::<crate::queries::RuleInTx>((rule,)).await?;
                let answer = PutRuleResponse {
                    rule: read_row::<Rule>(&stored.ok_or(Fault::Damaged)?.0)?.shown()?,
                };
                once.keep(tx, &answer).await?;
                Ok(answer)
            })
        })
        .await
    }

    /// Ends at `movement` the mandates that no rule needs. One without an answer stays listed
    /// and is ended by the next call.
    pub(crate) async fn drop_mandates(&self, ctx: &mut Context) -> Result<(), Fault> {
        self.boundaries
            .step_boundary(Boundary::new("Mandates", "retire", Moment::BeforeChange));
        let listed = ctx
            .transaction_boxed(Cause::operation("savings.Mandates"), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<RetireMandates>(()).await?) })
            })
            .await?;
        let (listed,) = listed.ok_or(Fault::Damaged)?;
        for mandate in listed.split_whitespace() {
            let id = row(mandate).ok_or(Fault::Damaged)?;
            self.boundaries.step_boundary(Boundary::new(
                "Mandates",
                "end_mandate",
                Moment::BeforeSending,
            ));
            if self.outside.end_mandate(*id.as_bytes()).await.is_err() {
                continue;
            }
            self.boundaries.step_boundary(Boundary::new(
                "Mandates",
                "ended",
                Moment::BeforeStoring,
            ));
            ctx.transaction_boxed(Cause::operation("savings.Mandates"), |tx| {
                Box::pin(async move {
                    tx.optional::<MandateEnded>((id,)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }
}

/// A new UUID of the kit.
pub(crate) fn fresh_id(clock: &dyn kit_ids::Clock, random: &dyn Random) -> RowId {
    rid!(SavingsId::new(clock, random))
}

/// The usual text form of a UUID.
pub(crate) fn uuid_text(bytes: [u8; 16]) -> String {
    let number = u128::from_be_bytes(bytes);
    let hex = format!("{number:032x}");
    let part = |from: usize, to: usize| hex.get(from..to).unwrap_or_default();
    format!(
        "{}-{}-{}-{}-{}",
        part(0, 8),
        part(8, 12),
        part(12, 16),
        part(16, 20),
        part(20, 32)
    )
}

/// The code of a reason.
pub(crate) fn reason_code(word: &str) -> Result<Code, Fault> {
    Code::parse(word).map_err(|_| Fault::Damaged)
}
