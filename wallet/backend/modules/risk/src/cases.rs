// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Cases (`risk.md` §3.2, §4.6): claimed by one person, decided by one or two. A case of a
//! restricted kind does not exist for a person without its right (`RSK-084`).

use kit_contract::{Admitted, Declared, Evidence};
use kit_db::{At, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::CaseId;

use crate::fault::Fault;
use crate::once::Once;
use crate::queries::{
    AddClearance, CaseOf, LockCase, MovementOpen, OpenCaseRow, Prohibit, ScreeningHits,
    ScreeningState, SetCase,
};
use crate::{
    AssignCaseRequest, AssignCaseResponse, DecideCaseRequest, DecideCaseResponse, RiskCaseKind,
    RiskCaseResult, RiskCaseState, RiskCaseSummary, RiskDecideStep, RiskError, RiskEvent,
    RiskModule, RiskMovementCause, RiskMovementRejected, RiskMovementReleased, RiskQueue, op,
};

/// The open case of a held movement, opened where there is none.
pub(crate) async fn held(tx: &mut Tx<'_>, movement: &str, seed: &str) -> Result<CaseId, Fault> {
    let id = crate::once::row(seed).ok_or(Fault::Damaged)?;
    let mut bytes = *id.as_bytes();
    if let Some(first) = bytes.first_mut() {
        *first ^= 1;
    }
    if tx
        .optional::<CaseOf>((movement, "held_movement"))
        .await?
        .is_none()
    {
        let id = RowId::new(bytes);
        tx.run::<OpenCaseRow>((id, "held_movement", movement, None, 8 * 3_600))
            .await?;
    }
    let found = tx.optional::<CaseOf>((movement, "held_movement")).await?;
    let (id, _) = found.ok_or(Fault::Damaged)?;
    CaseId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged)
}

/// The right that opens a kind of case.
fn right(kind: &str) -> &'static str {
    match kind {
        "screening" => "wallet.risk.screening",
        "insider" => "wallet.risk.insider",
        "aml" | "rating" => "wallet.risk.aml",
        _ => "wallet.risk.decide",
    }
}

fn staff<O: Declared>(admitted: &Admitted<O>) -> Result<(String, Option<String>), Fault> {
    match admitted.evidence() {
        Evidence::Staff(signed) => Ok((
            signed.staff().to_string(),
            signed.second().map(|s| s.to_string()),
        )),
        _ => Err(Fault::General(GeneralError::NotAllowed)),
    }
}

struct Case {
    id: RowId,
    kind: String,
    subject: String,
    party: Option<String>,
    state: String,
    assigned_to: Option<String>,
    proposed_by: Option<String>,
    result: Option<String>,
    revision: i32,
    due_at: At,
    way: Option<String>,
    remember: bool,
    note: Option<String>,
    evidence: Vec<String>,
}

/// The case, for a person who may see it; every other one gets "not found".
async fn lock<O: Declared>(
    tx: &mut Tx<'_>,
    admitted: &Admitted<O>,
    id: CaseId,
) -> Result<Case, Fault> {
    let id = RowId::new(id.to_bytes());
    let found = tx.lock::<LockCase>(&[id]).await?.into_iter().next();
    let found = found.filter(|row| admitted.holds(right(&row.0)));
    let row = found.ok_or(Fault::General(GeneralError::NotFound))?;
    let (
        kind,
        subject,
        party,
        state,
        assigned_to,
        proposed_by,
        result,
        revision,
        due_at,
        way,
        remember,
        note,
        evidence,
    ) = row;
    Ok(Case {
        id,
        kind,
        subject,
        party,
        state,
        assigned_to,
        proposed_by,
        result,
        revision,
        due_at,
        way,
        remember,
        note,
        evidence,
    })
}

fn summary(case: &Case) -> Result<RiskCaseSummary, Fault> {
    let queue = match case.kind.as_str() {
        "held_movement" => RiskQueue::HeldMovements,
        "screening" => RiskQueue::ScreeningHits,
        _ => RiskQueue::AmlAlerts,
    };
    let state = match case.state.as_str() {
        "open" => RiskCaseState::Open,
        "assigned" => RiskCaseState::Assigned,
        "proposed" => RiskCaseState::Proposed,
        _ => RiskCaseState::Decided,
    };
    let subject = match case.kind.as_str() {
        "screening" => case.party.as_deref().unwrap_or(&case.subject),
        _ => &case.subject,
    };
    Ok(RiskCaseSummary {
        case_id: CaseId::from_bytes(*case.id.as_bytes()).map_err(|_| Fault::Damaged)?,
        kind: RiskCaseKind::of(&case.kind).ok_or(Fault::Damaged)?,
        queue,
        state,
        subject_id: kit_contract::EntityRef::parse(subject).map_err(|_| Fault::Damaged)?,
        assigned_to: case
            .assigned_to
            .as_deref()
            .map(kit_ids::StaffId::parse)
            .transpose()
            .map_err(|_| Fault::Damaged)?,
        due_at: case.due_at.0,
        etag: kit_contract::Token::parse(&case.revision.to_string()).map_err(|_| Fault::Damaged)?,
    })
}

async fn save(
    tx: &mut Tx<'_>,
    case: &Case,
    decided_by: Option<&str>,
    reason: &str,
    measures: &[String],
) -> Result<(), Fault> {
    let params = (
        case.id,
        &*case.state,
        case.assigned_to.as_deref(),
        case.proposed_by.as_deref(),
        decided_by,
        case.result.as_deref(),
        Some(reason),
        case.note.as_deref(),
        &*case.evidence,
        case.way.as_deref(),
        case.remember,
        measures,
    );
    tx.run::<SetCase>(params).await?;
    Ok(())
}

/// Which results a kind of case has (§4.6).
fn fits(kind: &str, result: RiskCaseResult) -> bool {
    let words: &[&str] = match kind {
        "held_movement" => &["release", "reject"],
        "screening" => &["no_match", "match"],
        "aml" => &["no_suspicion", "watch", "suspicion"],
        "rating" => &["accepted", "not_accepted"],
        _ => &["confirmed", "false_alarm", "unclear"],
    };
    words.contains(&result.code())
}

fn two_persons(case: &Case) -> bool {
    let result = case.result.as_deref().unwrap_or("");
    matches!(result, "match" | "suspicion" | "accepted" | "not_accepted")
        || case.remember
        || case.kind == "insider"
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
        let mut case = lock(tx, admitted, request.case_id).await?;
        let (person, _) = staff(admitted)?;
        // Giving a case to somebody else is for the team leader and is not built.
        if request.assignee.to_string() != person {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        if case.state == "decided" || request.etag.as_str() != case.revision.to_string() {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        if case.state == "open" {
            "assigned".clone_into(&mut case.state);
        }
        case.assigned_to = Some(person);
        save(tx, &case, None, "claimed", &[]).await?;
        case.revision = case.revision.saturating_add(1);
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
        let mut case = lock(tx, admitted, request.case_id).await?;
        if case.state == "decided" || request.etag.as_str() != case.revision.to_string() {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        let (person, second) = staff(admitted)?;
        let decided_by = step(admitted, &request, &mut case, &person, second.as_deref())?;
        let measures: Vec<String> = request
            .measures
            .iter()
            .map(|m| m.code().to_owned())
            .collect();
        if decided_by.is_some() {
            "decided".clone_into(&mut case.state);
        }
        save(
            tx,
            &case,
            decided_by.as_deref(),
            request.reason_code.as_str(),
            &measures,
        )
        .await?;
        case.revision = case.revision.saturating_add(1);
        if let Some(by) = decided_by.as_deref() {
            self.effects(tx, &case, by).await?;
        }
        let response = DecideCaseResponse {
            case: summary(&case)?,
        };
        once.keep(tx, &response).await?;
        Ok(response)
    }

    /// What follows a decided case, in its transaction.
    async fn effects(&self, tx: &mut Tx<'_>, case: &Case, by: &str) -> Result<(), Fault> {
        match (case.kind.as_str(), case.result.as_deref().unwrap_or("")) {
            ("held_movement", result) => movement(tx, case, result).await?,
            ("screening", result) => self.screened(tx, case, result, by).await?,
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
            tx.run::<Prohibit>((&subject,)).await?;
            return Ok(());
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
        for hit in hits {
            let text = |name: &str| {
                hit.get(name)
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_owned()
            };
            let (list, entry, print) = (text("list"), text("entry"), text("fingerprint"));
            let params = (
                &*subject, &*list, &*entry, &*print, &*person, first, by, life,
            );
            tx.run::<AddClearance>(params).await?;
        }
        Ok(())
    }
}

/// Carries out one step; returns who decided, where the case is now decided.
fn step(
    admitted: &Admitted<op::DecideCase>,
    request: &DecideCaseRequest,
    case: &mut Case,
    person: &str,
    second: Option<&str>,
) -> Result<Option<String>, Fault> {
    if request.step == RiskDecideStep::Approve {
        // The second person approves what the first proposed, and changes nothing of it.
        if case.state != "proposed" {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        if case.proposed_by.as_deref() == Some(person) {
            return Err(Fault::Own(RiskError::ConflictOfInterest));
        }
        return Ok(Some(person.to_owned()));
    }
    if request.step == RiskDecideStep::SendBack {
        "assigned".clone_into(&mut case.state);
        case.proposed_by = None;
        case.result = None;
        return Ok(None);
    }
    if case.assigned_to.as_deref() != Some(person) {
        return Err(Fault::Own(RiskError::CaseNotAssigned));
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
    if (case.kind == "aml" && !reasoned) || !way {
        return Err(Fault::Own(RiskError::ReasoningMissing));
    }
    if request.step == RiskDecideStep::Propose {
        "proposed".clone_into(&mut case.state);
        case.proposed_by = Some(person.to_owned());
        return Ok(None);
    }
    if !two_persons(case) {
        return Ok(Some(person.to_owned()));
    }
    admitted
        .demand(&[
            kit_contract::Approval::FourEyes,
            kit_contract::Approval::Reason,
        ])
        .map_err(Fault::General)?;
    let second = second
        .filter(|s| *s != person)
        .ok_or(Fault::Own(RiskError::ConflictOfInterest))?;
    case.proposed_by = Some(person.to_owned());
    Ok(Some(second.to_owned()))
}

/// A decision on a held movement. A release needs a decided screening (`RSK-062`).
async fn movement(tx: &mut Tx<'_>, case: &Case, result: &str) -> Result<(), Fault> {
    let movement = &*case.subject;
    let movement_id = kit_ids::MovementId::parse(movement).map_err(|_| Fault::Damaged)?;
    let case_id = CaseId::from_bytes(*case.id.as_bytes()).map_err(|_| Fault::Damaged)?;
    let why = RiskMovementCause::Staff;
    let event = if result == "release" {
        if tx
            .optional::<MovementOpen>((movement,))
            .await?
            .is_some_and(|r| r.0)
        {
            return Err(Fault::Own(RiskError::ScreeningNotClear));
        }
        RiskEvent::MovementReleased(RiskMovementReleased {
            movement_id,
            case_id,
            cause: why,
        })
    } else {
        RiskEvent::MovementRejected(RiskMovementRejected {
            movement_id,
            case_id,
            cause: why,
        })
    };
    kit_events::write(tx, movement, &event).await?;
    Ok(())
}
