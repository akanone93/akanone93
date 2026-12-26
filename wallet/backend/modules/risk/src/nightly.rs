// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The time limit of a fraud report (`RSK-104`) and the recheck of decisions (`RSK-110`).

use kit_contract::{Refusal, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::Instant;

use crate::condition::Lit;
use crate::fault::{Fault, refusal};
use crate::once::uuid;
use crate::queries::{AddFraudReport, FraudDue, RecheckDay, Released};
use crate::rules::{Rule, RuleSet};
use crate::{RiskDecisionRecord, RiskError, RiskModule, RiskOutcome, RiskRuleMode};

/// The shares of `risk.recheckShare`, in parts of a million.
const SHARE: [u32; 2] = [1_000, 100_000];

/// What a recheck of one day found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rechecked {
    /// The decisions that were computed again.
    pub checked: usize,
    /// Those that differ, or that this instance cannot compute again.
    pub differing: Vec<String>,
}

type Stored = <RecheckDay as kit_db::Query>::Row;

/// How hard an outcome is. A challenge can end in `allow`, so it asks for nothing here.
const fn floor(outcome: RiskOutcome) -> u8 {
    match outcome {
        RiskOutcome::Hold => 1,
        RiskOutcome::Refuse => 2,
        _ => 0,
    }
}

fn of_word(word: &str) -> u8 {
    match word {
        "hold" => 1,
        "refuse" => 2,
        _ => 0,
    }
}

fn read_json(text: &str) -> Option<serde_json::Value> {
    serde_json::from_str(text).ok()
}

/// The rules that act on these stored facts at this time, by the rules of this instance.
fn acting<'s>(set: &'s RuleSet, facts: &serde_json::Value, millis: i64) -> Vec<&'s Rule> {
    let mut known = crate::condition::Facts::default();
    for (field, value) in facts.as_object().into_iter().flatten() {
        match value {
            serde_json::Value::Bool(flag) => known.flag(field, *flag),
            serde_json::Value::String(text) => known.text(field, text),
            other => {
                if let Some(number) = other.as_i64() {
                    known.number(field, number);
                }
            }
        }
    }
    let of = |field: &str| match known.0.get(field) {
        Some(Lit::Text(text)) => text.as_str(),
        _ => "",
    };
    let holds = |rule: &&Rule| {
        rule.mode == RiskRuleMode::Active
            && rule.alert.is_none()
            && rule.kinds.iter().any(|k| k == of("kind"))
            && (rule.types.is_empty() || rule.types.iter().any(|t| t == of("type")))
            && rule.from <= millis
            && rule.until.is_none_or(|until| millis < until)
            && rule.when.eval(&known).unwrap_or(rule.unknown_matches)
    };
    set.rules.iter().filter(holds).collect()
}

/// Whether the stored decision is what its facts and version give. An exemption is taken from
/// the record, but never for a mandatory rule.
fn agrees(set: &RuleSet, version: u32, row: &Stored, released: bool) -> bool {
    let (_, _, decision, record, facts, stored, _, _, millis) = row;
    let record = read_json(record).and_then(|v| RiskDecisionRecord::accept(v).ok());
    let (Some(record), Some(facts)) = (record, read_json(facts)) else {
        return false;
    };
    let ruled = format!("v{version}");
    let same = |v: &crate::RiskVersion| v.part.as_str() == "rules" && v.version.as_str() == ruled;
    if !record.versions.iter().any(same) || record.decision.code() != decision {
        return false;
    }
    let exempt: Vec<&str> = record
        .matches
        .iter()
        .filter(|m| m.exempted_by.is_some())
        .map(|m| m.rule_id.as_str())
        .collect();
    let acting: Vec<&Rule> = acting(set, &facts, *millis)
        .into_iter()
        .filter(|r| r.mandatory || !exempt.contains(&r.id.as_str()))
        .collect();
    let mut ids: Vec<&str> = acting.iter().map(|r| r.id.as_str()).collect();
    let mut kept: Vec<&str> = stored.iter().map(String::as_str).collect();
    ids.sort_unstable();
    kept.sort_unstable();
    let least = acting.iter().map(|r| floor(r.outcome.decision)).max();
    let least = least.unwrap_or(0);
    ids == kept && (of_word(decision) >= least || (released && least == 1))
}

impl RiskModule {
    /// Computes a share of the decisions of the 24 hours from `day` again, chosen with the root
    /// that the watch published, and reports every difference to the watch. A program calls it
    /// each night from a fresh start.
    ///
    /// # Errors
    /// Without rules in force, or with an unavailable database, nothing is checked.
    pub async fn recheck(
        &self,
        ctx: &mut Context,
        day: Instant,
        root: [u8; 32],
    ) -> Result<Rechecked, Refusal<RiskError>> {
        self.run_recheck(ctx, day, root).await.map_err(refusal)
    }

    async fn run_recheck(
        &self,
        ctx: &mut Context,
        day: Instant,
        root: [u8; 32],
    ) -> Result<Rechecked, Fault> {
        let set = self
            .in_force()
            .ok_or(Fault::Own(RiskError::DecisionNotAvailable))?;
        let [least, most] = SHARE;
        let share = i64::from(self.ports.settings().recheck_share_ppm.clamp(least, most));
        let (day, root) = (day.to_string(), root.to_vec());
        let rows = ctx
            .read_boxed(|rx| {
                let (day, root) = (day.clone(), root.clone());
                Box::pin(async move { rx.all::<RecheckDay>((&day, &root, share)).await })
            })
            .await?;
        let mut found = Rechecked {
            checked: rows.len(),
            ..Rechecked::default()
        };
        for row in rows {
            let (subject, amount, payee) = (row.1.clone(), row.6, row.7.clone());
            let released = ctx
                .read_boxed(|rx| {
                    let (subject, payee) = (subject.clone(), payee.clone());
                    Box::pin(async move {
                        let params = (&*subject, amount, payee.as_deref());
                        rx.optional::<Released>(params).await
                    })
                })
                .await?
                .is_some();
            if !agrees(&set.rules, set.rules.version, &row, released) {
                found.differing.push(uuid(row.0));
            }
        }
        if !found.differing.is_empty() {
            self.ports.decisions_differ(&found.differing);
        }
        Ok(found)
    }

    /// `reporting` has sent the report of a confirmed fraud to the authority: the alert ends.
    ///
    /// # Errors
    /// An unavailable database, or a text that is no case ID.
    pub async fn fraud_report_sent(
        &self,
        ctx: &mut Context,
        case_id: &str,
        report: &str,
    ) -> Result<(), Refusal<RiskError>> {
        let case = kit_ids::CaseId::parse(case_id)
            .map(|id| RowId::new(id.to_bytes()))
            .map_err(|_| refusal(Fault::invalid("case_id")))?;
        self.boundaries.step_boundary(Boundary::new(
            "risk.ReportSent",
            "fraud_report_sent 1",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("risk.ReportSent"), |tx| {
            Box::pin(note_report(tx, case, report))
        })
        .await
        .map_err(refusal)
    }

    /// Alerts staff at half of the time, on every run until the report is sent.
    pub(crate) async fn alert_fraud_reports(&self, ctx: &mut Context) -> Result<(), Fault> {
        let most = i64::from(self.ports.settings().upkeep_batch);
        let due = ctx
            .read_boxed(|rx| Box::pin(async move { rx.all::<FraudDue>((most,)).await }))
            .await?;
        for (case, due_at) in due {
            self.ports.fraud_report_due(&uuid(case), &due_at);
        }
        Ok(())
    }
}

async fn note_report(tx: &mut Tx<'_>, case: RowId, report: &str) -> Result<(), Fault> {
    tx.run::<AddFraudReport>((case, report)).await?;
    Ok(())
}
