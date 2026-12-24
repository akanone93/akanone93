// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `risk.Decide` and `risk.GetDecision` (`RSK-001` to `RSK-008`, `RSK-012`, `RSK-013`).

use kit_contract::{Admitted, Code, EntityRef, UuidText, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::CaseId;

use crate::condition::Facts;
use crate::facts::{Act, gather};
use crate::fault::Fault;
use crate::judge::{Verdict, judge};
use crate::once::{Once, row, uuid};
use crate::queries::{AddDecision, AddEntry, AddReport, FindDecision, LockSubjects, SetMark};
use crate::trial::written;
use crate::{
    DecideRequest, DecideResponse, GetDecisionRequest, GetDecisionResponse, RiskActResult,
    RiskDecisionRecord, RiskDecisionTaken, RiskEvent, RiskFact, RiskModule, RiskOutcome,
    RiskRuleMode, RiskScoreState, RiskVersion, Settings, op,
};

/// The version of the evaluator (`RSK-023`).
const EVALUATOR: &str = "1";

impl RiskModule {
    pub(crate) async fn decide_act(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Decide>,
        request: DecideRequest,
    ) -> Result<DecideResponse, Fault> {
        let settings = self.ports.settings();
        let started = self.clock.now();
        // One version from start to end; without a release there is no decision.
        let set = self
            .in_force()
            .ok_or(Fault::Own(crate::RiskError::DecisionNotAvailable))?;
        // Everything that leaves the database is asked before the transaction.
        let mut act = self.prepare(&settings, &request).await?;
        if !request.preview {
            self.ask_score(&settings, &request, &mut act).await;
        }
        let reports = self.ports.reports_to_connector();
        let (act, settings, request, set) = (&act, &*settings, &request, &*set);
        ctx.transaction_boxed(Cause::operation("risk.Decide"), |tx| {
            Box::pin(async move {
                if request.preview {
                    let mut facts = gather(tx, settings, request, act, set).await?;
                    let verdict = judge(tx, settings, request, act, set, &mut facts).await?;
                    return Ok(answer(None, &verdict));
                }
                let once = Once::of(admitted, request)?;
                if let Some(first) = once.first::<DecideResponse>(tx).await? {
                    return Ok(first);
                }
                tx.optional::<LockSubjects>((&act.subjects(),)).await?;
                let mut facts = gather(tx, settings, request, act, set).await?;
                let verdict = judge(tx, settings, request, act, set, &mut facts).await?;
                if matches!(verdict.outcome, RiskOutcome::Allow | RiskOutcome::Hold) {
                    write_entries(tx, request, act, &facts).await?;
                }
                let id = CaseId::new(&*self.clock, &*self.random).to_bytes();
                let id = uuid(RowId::new(id));
                let spent = self
                    .clock
                    .now()
                    .unix_millis()
                    .saturating_sub(started.unix_millis());
                let version = set.rules.version;
                let record = record(&id, version, request, &facts, &verdict, spent)?;
                let record = RiskDecisionRecord {
                    score_state: act.score_state,
                    ..record
                };
                store(tx, settings, request, &verdict, &record, &facts.facts).await?;
                let movement = request.subject_id.as_str();
                if verdict.outcome == RiskOutcome::Hold && movement.starts_with("mov_") {
                    crate::cases::held(tx, settings, movement, &id).await?;
                }
                tell(tx, request, &verdict, &record).await?;
                if reports {
                    report(tx, request, &record).await?;
                }
                let response = answer(Some(record.decision_id), &verdict);
                once.keep(tx, &response).await?;
                Ok::<_, Fault>(response)
            })
        })
        .await
    }

    pub(crate) async fn decision(
        &self,
        ctx: &mut Context,
        _: &Admitted<op::GetDecision>,
        request: GetDecisionRequest,
    ) -> Result<GetDecisionResponse, Fault> {
        let id = row(request.decision_id.as_str()).ok_or(Fault::invalid("decision_id"))?;
        let found = ctx
            .read_boxed(|rx| Box::pin(async move { rx.optional::<FindDecision>((id,)).await }))
            .await?;
        let (text,) = found.ok_or(Fault::General(GeneralError::NotFound))?;
        let value = serde_json::from_str(&text).map_err(|_| Fault::Damaged)?;
        let record = RiskDecisionRecord::accept(value).map_err(|_| Fault::Damaged)?;
        Ok(GetDecisionResponse { record })
    }
}

/// The answer to the asking module: no reason, value or score (`RSK-003`).
fn answer(decision_id: Option<UuidText>, verdict: &Verdict) -> DecideResponse {
    DecideResponse {
        decision_id,
        decision: verdict.outcome,
        challenge: verdict.challenge.clone(),
        not_before: verdict.not_before,
        customer_class: verdict.class,
    }
}

/// Counts the act as if it had happened, in the transaction of the decision (`RSK-012`). A
/// second ask for the same subject counts once; one with another amount is refused.
async fn write_entries(
    tx: &mut Tx<'_>,
    request: &DecideRequest,
    act: &Act,
    facts: &crate::facts::Gathered,
) -> Result<(), Fault> {
    let source = request.subject_id.as_str();
    for entry in act.entries(request, facts.first_payment) {
        let params = (
            source,
            entry.code,
            &*entry.key,
            None,
            entry.amount,
            &*entry.value,
        );
        let word = tx
            .optional::<AddEntry>(params)
            .await?
            .ok_or(Fault::Damaged)?;
        if word.0 == "CHANGED" {
            return Err(Fault::invalid("subject_id"));
        }
    }
    if let Some(party) = act.party.as_deref() {
        let now = kit_db::At(facts.now);
        tx.optional::<SetMark>((party, "last_act", now, "", false))
            .await?;
    }
    Ok(())
}

async fn store(
    tx: &mut Tx<'_>,
    settings: &Settings,
    request: &DecideRequest,
    verdict: &Verdict,
    record: &RiskDecisionRecord,
    facts: &Facts,
) -> Result<(), Fault> {
    let id = row(record.decision_id.as_str()).ok_or(Fault::Damaged)?;
    let party = record.party_id.map(|p| p.to_string());
    let text = record.write().to_string();
    let matched: Vec<String> = verdict
        .matches
        .iter()
        .filter(|m| m.mode == RiskRuleMode::Active && m.exempted_by.is_none())
        .map(|m| m.rule_id.as_str().to_owned())
        .collect();
    // An amount in another currency is one that cannot be read.
    let amount = request
        .amount
        .filter(|m| m.currency().code() == settings.currency)
        .map(kit_money::Money::minor_units)
        .filter(|a| *a >= 0);
    let payee = request
        .payee_ref
        .as_ref()
        .map(kit_contract::EntityRef::as_str);
    let staff = request.staff_id.map(|s| s.to_string());
    let incoming = request
        .source_kind
        .as_ref()
        .is_some_and(|k| k.as_str() == "external_account");
    let params = (
        id,
        request.kind.code(),
        request.subject_id.as_str(),
        party.as_deref(),
        verdict.outcome.code(),
        &*verdict.reason,
        &*text,
        &*written(facts),
        &*matched,
        &*verdict.silent,
        amount,
        payee,
        staff.as_deref(),
        &*verdict.held,
        incoming,
    );
    tx.run::<AddDecision>(params).await?;
    Ok(())
}

/// `risk.decisionTaken`, in the transaction of the decision.
async fn tell(
    tx: &mut Tx<'_>,
    request: &DecideRequest,
    verdict: &Verdict,
    record: &RiskDecisionRecord,
) -> Result<(), Fault> {
    let event = RiskEvent::DecisionTaken(RiskDecisionTaken {
        decision_id: record.decision_id.clone(),
        kind: request.kind,
        subject_id: record.subject_id.clone(),
        decision: verdict.outcome,
        customer_class: verdict.class,
    });
    kit_events::write(tx, record.subject_id.as_str(), &event).await?;
    Ok(())
}

/// The report for the connector: IDs, codes and amounts only (`RSK-051`).
async fn report(
    tx: &mut Tx<'_>,
    request: &DecideRequest,
    record: &RiskDecisionRecord,
) -> Result<(), Fault> {
    let id = row(record.decision_id.as_str()).ok_or(Fault::Damaged)?;
    let body = serde_json::json!({
        "decision_id": record.decision_id.as_str(),
        "kind": request.kind.code(),
        "subject_id": request.subject_id.as_str(),
        "decision": record.decision.code(),
        "amount_minor": request.amount.map(kit_money::Money::minor_units),
    });
    tx.run::<AddReport>((id, &body.to_string())).await?;
    Ok(())
}

fn code(text: &str) -> Result<Code, Fault> {
    Code::parse(text).map_err(|_| Fault::Damaged)
}

/// What staff read later: every fact, every match and the versions (`RSK-004`).
fn record(
    id: &str,
    rules: u32,
    request: &DecideRequest,
    facts: &crate::facts::Gathered,
    verdict: &Verdict,
    spent: i64,
) -> Result<RiskDecisionRecord, Fault> {
    let seen = facts.shown().map(|(field, value)| {
        Ok::<_, Fault>(RiskFact {
            field: code(&field)?,
            value: value.map(|v| code(&v)).transpose()?,
        })
    });
    let version = |part: &str, version: &str| {
        Ok::<_, Fault>(RiskVersion {
            part: code(part)?,
            version: code(version)?,
        })
    };
    Ok(RiskDecisionRecord {
        decision_id: UuidText::parse(id).map_err(|_| Fault::Damaged)?,
        kind: request.kind,
        subject_id: EntityRef::parse(request.subject_id.as_str()).map_err(|_| Fault::Damaged)?,
        party_id: request.party_id,
        facts: seen.collect::<Result<_, _>>()?,
        versions: vec![
            version("rules", &format!("v{rules}"))?,
            version("evaluator", EVALUATOR)?,
        ],
        matches: verdict.matches.clone(),
        score: facts.score,
        score_state: RiskScoreState::Off,
        decision: verdict.outcome,
        challenge: verdict.challenge.clone(),
        not_before: verdict.not_before,
        reason_code: code(&verdict.reason)?,
        customer_class: verdict.class,
        duration_ms: u32::try_from(spent).unwrap_or(0),
        case_id: None::<CaseId>,
        result: RiskActResult::Open,
    })
}
