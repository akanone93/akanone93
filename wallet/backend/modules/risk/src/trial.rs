// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The trial over the last 30 days and the silent run (`RSK-030`, `RSK-031`, `RSK-035`).

use kit_flow::{Boundary, Moment};
use std::collections::{BTreeMap, BTreeSet};

use kit_contract::{Admitted, Refusal};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use serde_json::{Value, json};

use crate::condition::{Facts, Lit};
use crate::fault::{Fault, refusal};
use crate::once::{Once, first_answer};
use crate::queries::{
    AddTrial, DueResults, EndRun, History, MarkDelivered, RunOf, SilentHits, StartRun, Surge,
    TrialActs, TrialOf,
};
use crate::release::content_hash;
use crate::rules::{Rule, RuleSet};
use crate::{
    RiskError, RiskModule, RiskOutcome, RiskSilentState, RiskTrialRow, StartSilentRunRequest,
    StartSilentRunResponse, StopSilentRunRequest, StopSilentRunResponse, TrialRulesRequest,
    TrialRulesResponse, op,
};

/// What one changed rule did over the acts.
#[derive(Default)]
struct Count {
    affected: u64,
    challenged: u64,
    held: u64,
    refused: u64,
    value: i64,
    overlaps: BTreeSet<String>,
    fraud_met: u64,
}

fn not_ready() -> Fault {
    Fault::Own(RiskError::RulesNotReady)
}

/// The facts of an act as they are stored.
pub(crate) fn written(facts: &Facts) -> String {
    let map: serde_json::Map<String, Value> = facts
        .0
        .iter()
        .map(|(field, value)| {
            let value = match value {
                Lit::Text(text) => json!(text),
                Lit::Flag(flag) => json!(flag),
                Lit::Number(number) => json!(number),
            };
            (field.clone(), value)
        })
        .collect();
    Value::Object(map).to_string()
}

fn read(text: &str) -> Result<Facts, Fault> {
    let value: Value = serde_json::from_str(text).map_err(|_| Fault::Damaged)?;
    let mut facts = Facts::default();
    for (field, value) in value.as_object().ok_or(Fault::Damaged)? {
        match value {
            Value::Bool(flag) => facts.flag(field, *flag),
            Value::String(text) => facts.text(field, text),
            other => facts.number(field, other.as_i64().ok_or(Fault::Damaged)?),
        }
    }
    Ok(facts)
}

fn matches(rule: &Rule, facts: &Facts) -> bool {
    let of = |field: &str| match facts.0.get(field) {
        Some(Lit::Text(text)) => text.as_str(),
        _ => "",
    };
    rule.kinds.iter().any(|k| k == of("kind"))
        && (rule.types.is_empty() || rule.types.iter().any(|t| t == of("type")))
        && rule.when.eval(facts).unwrap_or(rule.unknown_matches)
}

fn count(
    changed: &[&Rule],
    set: &RuleSet,
    acts: &[(Facts, bool)],
    into: &mut BTreeMap<String, Count>,
) {
    for (facts, fraud) in acts {
        for rule in changed.iter().filter(|r| matches(r, facts)) {
            let row = into.entry(rule.id.clone()).or_default();
            row.affected = row.affected.saturating_add(1);
            let part = match rule.outcome.decision {
                RiskOutcome::Challenge => &mut row.challenged,
                RiskOutcome::Hold => &mut row.held,
                _ => &mut row.refused,
            };
            *part = part.saturating_add(1);
            if let Some(Lit::Number(amount)) = facts.0.get("amount") {
                row.value = row.value.saturating_add(*amount);
            }
            row.fraud_met = row.fraud_met.saturating_add(u64::from(*fraud));
            let others = set
                .rules
                .iter()
                .filter(|o| o.id != rule.id && matches(o, facts));
            row.overlaps.extend(others.map(|o| o.id.clone()));
        }
    }
}

impl RiskModule {
    pub(crate) async fn trial(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::TrialRules>,
        request: TrialRulesRequest,
    ) -> Result<TrialRulesResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = first_answer(&self.boundaries, ctx, &once, "risk.TrialRules").await? {
            return Ok(first);
        }
        let version = self
            .ports
            .rule_version(&request.version_id.to_string())
            .await;
        let version = version
            .filter(|v| v.checked)
            .ok_or(Fault::General(GeneralError::NotFound))?;
        let catalog = self.ports.catalog();
        let set = RuleSet::read(0, &version.rules, &version.mandatory, &catalog)
            .map_err(|_| Fault::Own(RiskError::RuleSetInvalid))?;
        let before = self.in_force();
        let changed: Vec<&Rule> = set
            .rules
            .iter()
            .filter(|r| {
                before
                    .as_ref()
                    .is_none_or(|b| !b.rules.rules.iter().any(|o| o.same(r)))
            })
            .collect();
        let mut counts: BTreeMap<String, Count> = changed
            .iter()
            .map(|r| (r.id.clone(), Count::default()))
            .collect();
        let full = ctx
            .read_boxed(|rx| Box::pin(async move { rx.optional::<History>(()).await }))
            .await?
            .is_some_and(|r| r.0);
        if full {
            self.replay(ctx, &changed, &set, &mut counts).await?;
        } else {
            let reference = self.ports.reference_acts();
            if reference.is_empty() {
                return Err(not_ready());
            }
            let acts = reference.iter().map(|t| Ok((read(t)?, false)));
            count(
                &changed,
                &set,
                &acts.collect::<Result<Vec<_>, Fault>>()?,
                &mut counts,
            );
        }
        let hash = content_hash(&version.rules);
        self.keep_trial(ctx, &once, &hash, counts, !full).await
    }

    /// The stored acts of 30 days, page by page.
    async fn replay(
        &self,
        ctx: &mut Context,
        changed: &[&Rule],
        set: &RuleSet,
        counts: &mut BTreeMap<String, Count>,
    ) -> Result<(), Fault> {
        let most = i64::from(self.ports.settings().upkeep_batch);
        // The next page starts behind this row; its time is read in the database, which
        // keeps it more precisely than an `Instant`.
        let mut after = RowId::new([0; 16]);
        loop {
            let id = after;
            let rows = ctx
                .read_boxed(|rx| Box::pin(async move { rx.all::<TrialActs>((id, most)).await }))
                .await?;
            let Some(last) = rows.last() else {
                return Ok(());
            };
            after = last.0;
            let acts = rows
                .iter()
                .map(|(_, facts, fraud)| Ok((read(facts)?, *fraud)));
            count(
                changed,
                set,
                &acts.collect::<Result<Vec<_>, Fault>>()?,
                counts,
            );
        }
    }

    /// Stores the result and hands it to `config.PutTrial`.
    async fn keep_trial(
        &self,
        ctx: &mut Context,
        once: &Once,
        hash: &str,
        counts: BTreeMap<String, Count>,
        reference_data: bool,
    ) -> Result<TrialRulesResponse, Fault> {
        let currency = self.ports.settings().currency.clone();
        let currency = kit_money::Currency::parse(&currency).map_err(|_| Fault::Damaged)?;
        let code = |t: &str| kit_contract::Code::parse(t).map_err(|_| Fault::Damaged);
        let rules = counts
            .into_iter()
            .map(|(id, c)| {
                Ok(RiskTrialRow {
                    rule_id: code(&id)?,
                    affected: c.affected,
                    challenged: c.challenged,
                    held: c.held,
                    refused: c.refused,
                    value: kit_money::Money::new(currency, c.value),
                    overlaps: c
                        .overlaps
                        .iter()
                        .map(|o| code(o))
                        .collect::<Result<_, _>>()?,
                    fraud_met: c.fraud_met,
                })
            })
            .collect::<Result<Vec<_>, Fault>>()?;
        let response = TrialRulesResponse {
            rules,
            reference_data,
        };
        let text = kit_contract::Wire::write(&response).to_string();
        self.boundaries.step_boundary(Boundary::new(
            "risk.trial",
            "keep_trial 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("risk.StartTrial"), |tx| {
            Box::pin(once.start(tx))
        })
        .await?;
        if !self.ports.put_trial(hash.as_bytes(), "trial", &text).await {
            let after = core::time::Duration::from_secs(5);
            return Err(Fault::General(GeneralError::DependencyUnavailable {
                after,
            }));
        }
        let (text, response) = (&*text, &response);
        self.boundaries.step_boundary(Boundary::new(
            "risk.trial",
            "keep_trial 2",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("risk.TrialRules"), |tx| {
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok(first);
                }
                tx.run::<AddTrial>((hash, text)).await?;
                once.keep(tx, response).await?;
                Ok::<_, Fault>(response.clone())
            })
        })
        .await
    }

    pub(crate) async fn start_run(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::StartSilentRun>,
        request: StartSilentRunRequest,
    ) -> Result<StartSilentRunResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let id = request.version_id.to_string();
        let version = self.ports.rule_version(&id).await;
        let version = version
            .filter(|v| v.checked)
            .ok_or(Fault::General(GeneralError::NotFound))?;
        let hash = content_hash(&version.rules);
        if tx.optional::<TrialOf>((&hash,)).await?.is_none() {
            return Err(not_ready());
        }
        let key = RowId::new(request.version_id.to_bytes());
        let period = i64::from(self.ports.settings().silent_period_seconds);
        tx.run::<StartRun>((key, &hash, &version.rules, &version.mandatory, period))
            .await?;
        let found = tx.optional::<RunOf>((key,)).await?.ok_or(Fault::Damaged)?;
        // A run that has ended, or one of other content, is not started again.
        if found.0 != hash || found.1 != "running" {
            return Err(not_ready());
        }
        let response = StartSilentRunResponse {
            state: RiskSilentState::Running,
            ready_at: found.2.0,
        };
        once.keep(tx, &response).await?;
        Ok(response)
    }

    pub(crate) async fn stop_run(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::StopSilentRun>,
        request: StopSilentRunRequest,
    ) -> Result<StopSilentRunResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        let once = &once;
        let key = RowId::new(request.version_id.to_bytes());
        self.boundaries.step_boundary(Boundary::new(
            "risk.trial",
            "stop_run 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("risk.StopSilentRun"), |tx| {
            Box::pin(async move {
                if let Some(first) = once.first(tx).await? {
                    return Ok(first);
                }
                let found = tx.optional::<RunOf>((key,)).await?;
                found.ok_or(Fault::General(GeneralError::NotFound))?;
                tx.run::<EndRun>((key,)).await?;
                let response = StopSilentRunResponse {
                    state: RiskSilentState::Ended,
                };
                once.keep(tx, &response).await?;
                Ok::<_, Fault>(response)
            })
        })
        .await
    }

    /// Whether this content may be signed: its silent run has lasted its period (`RSK-031`).
    ///
    /// # Errors
    /// `WLT-1702` until then, and an unavailable database.
    pub async fn ready_to_sign(
        &self,
        ctx: &mut Context,
        rules: &str,
    ) -> Result<(), Refusal<RiskError>> {
        let hash = content_hash(rules);
        let hash = &*hash;
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.optional::<crate::queries::ReleaseReady>((hash,)).await })
            })
            .await
            .map_err(|e| refusal(e.into()))?;
        if found.is_some_and(|(silent, acted)| silent || acted) {
            Ok(())
        } else {
            Err(RiskError::RulesNotReady.into())
        }
    }

    /// The results of silent runs that are ready, and the alert on a surge.
    pub(crate) async fn watch_rules(&self, ctx: &mut Context) -> Result<(), Fault> {
        let settings = self.ports.settings();
        let most = i64::from(settings.upkeep_batch);
        let factor = i32::from(settings.surge_factor_tenths);
        let (due, surge) = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let due = rx.all::<DueResults>((most,)).await?;
                    let surge = rx.optional::<Surge>((factor,)).await?;
                    Ok::<_, Fault>((due, surge.and_then(|r| r.0)))
                })
            })
            .await?;
        if let Some(rules) = surge {
            self.ports.surge(&rules);
        }
        for (version, hash) in due {
            self.deliver(ctx, version, &hash, most).await?;
        }
        Ok(())
    }

    async fn deliver(
        &self,
        ctx: &mut Context,
        version: RowId,
        hash: &str,
        most: i64,
    ) -> Result<(), Fault> {
        let hits = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<SilentHits>((version, most)).await }))
            .await?;
        let hits: serde_json::Map<String, Value> = hits
            .into_iter()
            .map(|(hit, n)| {
                (
                    hit.split(':').nth(1).unwrap_or_default().to_owned(),
                    json!(n),
                )
            })
            .collect();
        let text = Value::Object(hits).to_string();
        if self.ports.put_trial(hash.as_bytes(), "silent", &text).await {
            self.boundaries.step_boundary(Boundary::new(
                "risk.trial",
                "deliver 1",
                Moment::BeforeChange,
            ));
            ctx.transaction_boxed(Cause::operation("risk.SilentResult"), |tx| {
                Box::pin(async move {
                    tx.run::<MarkDelivered>((version,)).await?;
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        }
        Ok(())
    }
}
