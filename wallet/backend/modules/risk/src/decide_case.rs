// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `risk.AssignCase` and `risk.DecideCase`: claimed by one person, decided by one or two,
//! and what follows a decision.

use kit_contract::{Admitted, Approval};
use kit_db::Tx;
use kit_errors::GeneralError;

use crate::cases::{
    Case, case_id, closed, conflict, lock, restricted, right, save, staff, summary,
};
use crate::fault::Fault;
use crate::once::Once;
use crate::queries::{
    AddClearance, AddFraudDeadline, MovementOpen, Prohibit, ScreeningHits, ScreeningState,
};
use crate::{
    AssignCaseRequest, AssignCaseResponse, DecideCaseRequest, DecideCaseResponse, RiskCaseResult,
    RiskDecideStep, RiskError, RiskEvent, RiskModule, RiskMovementCause, RiskMovementRejected,
    RiskMovementReleased, op,
};

/// Which results a kind of case has (§4.6).
fn fits(kind: &str, result: RiskCaseResult) -> bool {
    let words: &[&str] = match kind {
        "held_movement" => &["release", "reject"],
        "screening" => &["no_match", "match"],
        "aml" => &["no_suspicion", "watch", "suspicion"],
        "rating" => &[],
        "customer_report" => &["confirmed", "not_confirmed", "false_report", "withdrawn"],
        _ => &["confirmed", "false_alarm", "unclear"],
    };
    words.contains(&result.code())
}

/// Whether two persons must say this (§4.6). A release is by one person only where both the
/// amount and the limit can be read and the amount does not pass it (`RSK-093`).
fn two_persons(case: &Case, measures: &[String]) -> bool {
    let result = case.result.as_deref().unwrap_or("");
    let above = case
        .amount
        .zip(case.limit)
        .is_none_or(|(amount, limit)| amount > limit);
    matches!(result, "match" | "suspicion")
        || case.remember
        || case.kind == "insider"
        || !measures.is_empty()
        || (case.kind == "customer_report" && result == "confirmed")
        || (case.kind == "held_movement" && result == "release" && above)
}

impl RiskModule {
    pub(crate) async fn assign(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AssignCase>,
        request: AssignCaseRequest,
    ) -> Result<AssignCaseResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let mut case = lock(tx, &*self.ports, admitted, request.case_id, true).await?;
        let (person, _) = staff(admitted)?;
        let assignee = request.assignee.to_string();
        let leads = admitted.holds("wallet.risk.lead")
            && (!restricted(&case.kind) || admitted.holds(right(&case.kind)));
        // Claiming takes the right of the kind and a case that nobody has.
        let own = assignee == person
            && admitted.holds(right(&case.kind))
            && case.assigned_to.as_ref().is_none_or(|a| *a == person);
        if !own && !leads {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        let stale = request.etag.as_str() != case.revision.to_string();
        if stale || !matches!(case.state.as_str(), "open" | "assigned" | "waiting") {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        let (mine, related) = conflict(tx, core::slice::from_ref(&assignee), &case.parties).await?;
        if mine || related {
            return Err(Fault::Own(RiskError::ConflictOfInterest));
        }
        if case.state == "open" {
            "assigned".clone_into(&mut case.state);
        }
        case.assigned_to = Some(assignee);
        save(tx, &mut case, None, "claimed", &[]).await?;
        let response = AssignCaseResponse {
            case: summary(&case)?,
        };
        once.keep(tx, &response).await?;
        Ok(response)
    }

    pub(crate) async fn decide_case_now(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DecideCase>,
        request: DecideCaseRequest,
    ) -> Result<DecideCaseResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let mut case = lock(tx, &*self.ports, admitted, request.case_id, false).await?;
        if case.state == "decided" || request.etag.as_str() != case.revision.to_string() {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        // The limit that acts is the lower one of the hold and of now.
        let now = self.ports.settings().release_limit.filter(|l| *l >= 0);
        case.limit = case.limit.zip(now).map(|(a, b)| a.min(b));
        let mut measures: Vec<String> = request
            .measures
            .iter()
            .map(|m| m.code().to_owned())
            .collect();
        measures.sort_unstable();
        measures.dedup();
        let decided_by = step(admitted, &request, &mut case, &measures)?;
        if decided_by.is_some() {
            "decided".clone_into(&mut case.state);
        }
        // A release after the deadline is too late, however it was asked.
        if case.overdue && case.result.as_deref() == Some("release") {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        let reason = request.reason_code.as_str();
        save(tx, &mut case, decided_by.as_deref(), reason, &measures).await?;
        if let Some(by) = decided_by.as_deref() {
            self.effects(tx, &case, by).await?;
            self.follow(tx, &case, by, &measures).await?;
            let result = case.result.as_deref().and_then(RiskCaseResult::of);
            closed(tx, case.id, &case.kind, case.shown_subject(), result).await?;
        }
        let response = DecideCaseResponse {
            case: summary(&case)?,
        };
        once.keep(tx, &response).await?;
        Ok(response)
    }

    /// What follows a decided case, in its transaction.
    async fn effects(&self, tx: &mut Tx<'_>, case: &Case, by: &str) -> Result<(), Fault> {
        let result = case.result.as_deref().unwrap_or("");
        match case.kind.as_str() {
            "held_movement" => movement(tx, case, result).await?,
            "screening" => self.screened(tx, case, result, by).await?,
            "fraud" | "customer_report" if result == "confirmed" => {
                let hours = self.ports.settings().fraud_report_hours.unwrap_or(0);
                tx.run::<AddFraudDeadline>((case.id, i64::from(hours)))
                    .await?;
            }
            _ => {}
        }
        Ok(())
    }

    async fn screened(
        &self,
        tx: &mut Tx<'_>,
        case: &Case,
        result: &str,
        by: &str,
    ) -> Result<(), Fault> {
        let id = crate::once::row(&case.subject).ok_or(Fault::Damaged)?;
        tx.run::<ScreeningState>((id, result)).await?;
        let found = tx.optional::<ScreeningHits>((id,)).await?;
        let (subject, _, hits) = found.ok_or(Fault::Damaged)?;
        if result == "match" {
            // RSK-066: the rating acts at once; the restriction is repeated until done.
            let [_, _, days] = self.ports.settings().rating.review_days;
            let days = i32::try_from(days).unwrap_or(0);
            tx.run::<Prohibit>((&subject, days)).await?;
            return self.rating_changed(tx, &subject).await;
        }
        if !case.remember {
            return Ok(());
        }
        let person = self
            .ports
            .person(&subject)
            .await
            .ok_or(Fault::General(GeneralError::NotFound))?;
        let person = self.person_fingerprint(&person);
        let first = case.proposed_by.as_deref().ok_or(Fault::Damaged)?;
        let life = i64::from(self.ports.settings().clearance_life_seconds);
        let hits: Vec<serde_json::Value> =
            serde_json::from_str(&hits).map_err(|_| Fault::Damaged)?;
        let of = |name: &str| -> Vec<String> {
            let text = |hit: &serde_json::Value| hit.get(name)?.as_str().map(str::to_owned);
            hits.iter().map(|h| text(h).unwrap_or_default()).collect()
        };
        let (lists, entries, prints) = (of("list"), of("entry"), of("fingerprint"));
        let params = (
            &*subject, &*lists, &*entries, &*prints, &*person, first, by, life,
        );
        tx.run::<AddClearance>(params).await?;
        Ok(())
    }
}

/// The second person approves what the first proposed, and changes nothing of it.
fn approve(case: &Case, person: String) -> Result<Option<String>, Fault> {
    if case.state != "proposed" {
        return Err(Fault::General(GeneralError::ChangedMeanwhile));
    }
    if case.proposed_by.as_deref() == Some(&*person) {
        return Err(Fault::Own(RiskError::ConflictOfInterest));
    }
    Ok(Some(person))
}

fn send_back(case: &mut Case) -> Result<Option<String>, Fault> {
    if case.state != "proposed" {
        return Err(Fault::General(GeneralError::ChangedMeanwhile));
    }
    "assigned".clone_into(&mut case.state);
    case.proposed_by = None;
    case.result = None;
    Ok(None)
}

/// Takes what the person who claimed the case says of it into the case.
fn propose(
    request: &DecideCaseRequest,
    case: &mut Case,
    measures: &[String],
    person: &str,
) -> Result<(), Fault> {
    if case.assigned_to.as_deref() != Some(person) {
        return Err(Fault::Own(RiskError::CaseNotAssigned));
    }
    if case.state != "assigned" && case.state != "waiting" {
        return Err(Fault::General(GeneralError::ChangedMeanwhile));
    }
    let result = request.result.filter(|r| fits(&case.kind, *r));
    let result = result.ok_or(Fault::invalid("result"))?;
    case.result = Some(result.code().to_owned());
    case.remember = request.remember_false_match && result == RiskCaseResult::NoMatch;
    case.note = request.note_ref.map(|n| n.to_string());
    case.evidence = request
        .evidence
        .iter()
        .map(|e| e.as_str().to_owned())
        .collect();
    case.way = request.suspicion_way.map(|w| w.code().to_owned());
    // RSK-082 and RSK-086: reasoning, evidence and the chosen way.
    let reasoned = case.note.is_some() && !case.evidence.is_empty();
    let way = result != RiskCaseResult::Suspicion || case.way.is_some();
    // A match brings a report of suspicion, which carries its reasoning (RSK-066).
    let unexplained = result == RiskCaseResult::Match && case.note.is_none();
    if (case.kind == "aml" && !reasoned) || !way || unexplained {
        return Err(Fault::Own(RiskError::ReasoningMissing));
    }
    let report = measures.iter().any(|m| m == "suspicion_report");
    if report && result != RiskCaseResult::Suspicion {
        return Err(Fault::invalid("measures"));
    }
    Ok(())
}

/// Carries out one step; returns who decided, where the case is now decided.
fn step(
    admitted: &Admitted<op::DecideCase>,
    request: &DecideCaseRequest,
    case: &mut Case,
    measures: &[String],
) -> Result<Option<String>, Fault> {
    let (person, second) = staff(admitted)?;
    if request.step == RiskDecideStep::Approve {
        return approve(case, person);
    }
    if request.step == RiskDecideStep::SendBack {
        return send_back(case);
    }
    propose(request, case, measures, &person)?;
    if request.step == RiskDecideStep::Propose {
        "proposed".clone_into(&mut case.state);
        case.proposed_by = Some(person);
        return Ok(None);
    }
    if !two_persons(case, measures) {
        return Ok(Some(person));
    }
    admitted
        .demand(&[Approval::FourEyes, Approval::Reason])
        .map_err(Fault::General)?;
    let second = second
        .filter(|s| *s != person)
        .ok_or(Fault::Own(RiskError::ConflictOfInterest))?;
    case.proposed_by = Some(person);
    Ok(Some(second))
}

/// A decision on a held movement. A release needs a decided screening (`RSK-062`).
async fn movement(tx: &mut Tx<'_>, case: &Case, result: &str) -> Result<(), Fault> {
    let movement = &*case.subject;
    let parsed = kit_ids::MovementId::parse(movement).map_err(|_| Fault::Damaged)?;
    let id = case_id(case.id)?;
    let why = RiskMovementCause::Staff;
    let event = if result == "release" {
        let open = tx.optional::<MovementOpen>((movement,)).await?;
        if open.is_some_and(|r| r.0) {
            return Err(Fault::Own(RiskError::ScreeningNotClear));
        }
        RiskEvent::MovementReleased(RiskMovementReleased {
            movement_id: parsed,
            case_id: id,
            cause: why,
        })
    } else {
        RiskEvent::MovementRejected(RiskMovementRejected {
            movement_id: parsed,
            case_id: id,
            cause: why,
        })
    };
    kit_events::write(tx, movement, &event).await?;
    Ok(())
}
