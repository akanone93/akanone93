// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Cases (`risk.md` §3.2, §4.6): how one is opened, read for a person and written. A case of
//! a restricted kind, and one about the person themselves, does not exist for them.

use kit_contract::{Admitted, Declared, EntityRef, Evidence, Token};
use kit_db::{At, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{CaseId, StaffId};

use crate::fault::Fault;
use crate::ports::Ports;
use crate::queries::{CaseMore, CaseOf, Conflict, LockCase, OpenCaseRow, OwnParties, SetCase};
use crate::{
    RiskCaseClosed, RiskCaseKind, RiskCaseOpened, RiskCaseResult, RiskCaseState, RiskCaseSummary,
    RiskError, RiskEvent, RiskQueue, Settings,
};

/// A case to be opened.
pub(crate) struct New<'a> {
    pub(crate) id: RowId,
    pub(crate) kind: &'a str,
    pub(crate) subject: &'a str,
    pub(crate) party: Option<&'a str>,
    pub(crate) parties: &'a [String],
    pub(crate) seconds: i64,
}

/// Opens a case where no open one of this kind is about the subject; returns the open one.
pub(crate) async fn open(
    tx: &mut Tx<'_>,
    settings: &Settings,
    new: New<'_>,
) -> Result<CaseId, Fault> {
    let params = (
        new.id,
        new.kind,
        new.subject,
        new.party,
        new.seconds,
        settings.release_limit.filter(|limit| *limit >= 0),
        new.parties,
    );
    let added = tx.run::<OpenCaseRow>(params).await?;
    let found = tx.optional::<CaseOf>((new.subject, new.kind)).await?;
    let (id, due) = found.ok_or(Fault::Damaged)?;
    let id = case_id(id)?;
    if added > 0 {
        let restricted = restricted(new.kind);
        let event = RiskEvent::CaseOpened(RiskCaseOpened {
            case_id: id,
            kind: (!restricted).then(|| kind_of(new.kind)).transpose()?,
            queue: queue(new.kind),
            subject_id: (!restricted)
                .then(|| entity(new.party.unwrap_or(new.subject)))
                .transpose()?,
            due_at: (!restricted).then_some(due.0),
        });
        kit_events::write(tx, &id.to_string(), &event).await?;
    }
    Ok(id)
}

/// The open case of a held movement, opened where there is none.
pub(crate) async fn held(
    tx: &mut Tx<'_>,
    settings: &Settings,
    movement: &str,
    seed: &str,
) -> Result<CaseId, Fault> {
    let id = crate::once::row(seed).ok_or(Fault::Damaged)?;
    let mut bytes = *id.as_bytes();
    if let Some(first) = bytes.first_mut() {
        *first ^= 1;
    }
    let new = New {
        id: RowId::new(bytes),
        kind: "held_movement",
        subject: movement,
        party: None,
        parties: &[],
        seconds: settings.cases.deadline("held_movement"),
    };
    let case = open(tx, settings, new).await?;
    let row = RowId::new(case.to_bytes());
    let by = case.to_string();
    tx.run::<crate::queries::AddEvidenceRow>((row, "movement", movement, &by))
        .await?;
    Ok(case)
}

/// `risk.caseClosed`, in the transaction of the decision.
pub(crate) async fn closed(
    tx: &mut Tx<'_>,
    row: RowId,
    kind: &str,
    subject: &str,
    result: Option<RiskCaseResult>,
) -> Result<(), Fault> {
    let restricted = restricted(kind);
    let id = case_id(row)?;
    let event = RiskEvent::CaseClosed(RiskCaseClosed {
        case_id: id,
        queue: queue(kind),
        kind: (!restricted).then(|| kind_of(kind)).transpose()?,
        subject_id: (!restricted).then(|| entity(subject)).transpose()?,
        result: if restricted { None } else { result },
    });
    kit_events::write(tx, &id.to_string(), &event).await?;
    Ok(())
}

/// An ID that is the same for the same two texts, for a case opened by a change.
pub(crate) trait Derived: Sized {
    fn derived(first: &str, second: &str) -> Result<Self, Fault>;
}

impl Derived for CaseId {
    fn derived(first: &str, second: &str) -> Result<Self, Fault> {
        let text = format!("{first}|{second}");
        let digest = aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256, text.as_bytes());
        let mut bytes = [0_u8; 16];
        for (to, from) in bytes.iter_mut().zip(digest.as_ref()) {
            *to = *from;
        }
        let mut id = u128::from_be_bytes(bytes);
        // The form of a UUID of version 7, which an ID of a case has.
        id = id & !(0xF_u128 << 76) | 0x7_u128 << 76;
        id = id & !(0x3_u128 << 62) | 0x2_u128 << 62;
        CaseId::from_bytes(id.to_be_bytes()).map_err(|_| Fault::Damaged)
    }
}

pub(crate) fn case_id(row: RowId) -> Result<CaseId, Fault> {
    CaseId::from_bytes(*row.as_bytes()).map_err(|_| Fault::Damaged)
}

fn kind_of(kind: &str) -> Result<RiskCaseKind, Fault> {
    RiskCaseKind::of(kind).ok_or(Fault::Damaged)
}

fn entity(text: &str) -> Result<EntityRef, Fault> {
    EntityRef::parse(text).map_err(|_| Fault::Damaged)
}

/// The kinds whose existence only holders of their right may learn (§4.6, `RSK-084`).
pub(crate) fn restricted(kind: &str) -> bool {
    matches!(kind, "aml" | "insider")
}

pub(crate) fn queue(kind: &str) -> RiskQueue {
    match kind {
        "held_movement" => RiskQueue::HeldMovements,
        "screening" => RiskQueue::ScreeningHits,
        "customer_report" => RiskQueue::FraudReports,
        _ => RiskQueue::AmlAlerts,
    }
}

/// The right that opens a kind of case. A rating is decided with `risk.SetRating`, whose
/// right no operation on cases carries.
pub(crate) fn right(kind: &str) -> &'static str {
    match kind {
        "screening" => "wallet.risk.screening",
        "insider" => "wallet.risk.insider",
        "aml" => "wallet.risk.aml",
        "rating" => "wallet.risk.rating",
        _ => "wallet.risk.decide",
    }
}

/// The member of staff who signed, and the second one.
pub(crate) fn staff<O: Declared>(
    admitted: &Admitted<O>,
) -> Result<(String, Option<String>), Fault> {
    match admitted.evidence() {
        Evidence::Staff(signed) => Ok((
            signed.staff().to_string(),
            signed.second().map(|s| s.to_string()),
        )),
        _ => Err(Fault::General(GeneralError::NotAllowed)),
    }
}

/// Whether one of these persons of the staff is one of the parties, or a relation of one.
pub(crate) async fn conflict(
    tx: &mut Tx<'_>,
    persons: &[String],
    parties: &[String],
) -> Result<(bool, bool), Fault> {
    let found = tx.optional::<Conflict>((persons, parties)).await?;
    found.ok_or(Fault::Damaged)
}

pub(crate) struct Case {
    pub(crate) id: RowId,
    pub(crate) kind: String,
    pub(crate) subject: String,
    pub(crate) party: Option<String>,
    pub(crate) state: String,
    pub(crate) assigned_to: Option<String>,
    pub(crate) proposed_by: Option<String>,
    pub(crate) result: Option<String>,
    pub(crate) revision: i32,
    pub(crate) due_at: At,
    pub(crate) way: Option<String>,
    pub(crate) remember: bool,
    pub(crate) note: Option<String>,
    pub(crate) evidence: Vec<String>,
    pub(crate) parties: Vec<String>,
    pub(crate) amount: Option<i64>,
    pub(crate) limit: Option<i64>,
    pub(crate) prepared_by: Option<String>,
    /// The deadline has passed and a release is no longer possible.
    pub(crate) overdue: bool,
}

impl Case {
    pub(crate) fn shown_subject(&self) -> &str {
        match self.kind.as_str() {
            "screening" => self.party.as_deref().unwrap_or(&self.subject),
            _ => &self.subject,
        }
    }
}

/// The case with its row locked, whoever asks.
pub(crate) async fn lock_row(tx: &mut Tx<'_>, id: RowId) -> Result<Option<Case>, Fault> {
    let Some(row) = tx.lock::<LockCase>(&[id]).await?.into_iter().next() else {
        return Ok(None);
    };
    let more = tx.optional::<CaseMore>((id,)).await?;
    let (parties, amount, limit, prepared_by, overdue) = more.ok_or(Fault::Damaged)?;
    let (kind, subject, party, state, assigned_to, proposed_by, result, revision, due_at) = (
        row.0, row.1, row.2, row.3, row.4, row.5, row.6, row.7, row.8,
    );
    Ok(Some(Case {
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
        way: row.9,
        remember: row.10,
        note: row.11,
        evidence: row.12,
        parties,
        amount,
        limit,
        prepared_by,
        overdue,
    }))
}

/// Whether a case of the kind `insider` is about one of these persons of the staff or about
/// somebody whom they lead (W-0022, P1 15). Where nobody knows whom they lead, it is.
async fn hidden(
    tx: &mut Tx<'_>,
    ports: &dyn Ports,
    persons: &[String],
    case: &Case,
) -> Result<bool, Fault> {
    let mut concerned = persons.to_vec();
    for person in persons {
        let Some(led) = ports.led_by(person).await else {
            return Ok(true);
        };
        concerned.extend(led);
    }
    if concerned.contains(&case.subject) {
        return Ok(true);
    }
    let own = tx.all::<OwnParties>((&concerned[..],)).await?;
    Ok(own.iter().any(|(party,)| case.parties.contains(party)))
}

/// The case, for a person who may work on it. One without the right of its kind, and the
/// person it is about, get "not found"; a relation or the preparer get `WLT-1705`.
pub(crate) async fn lock<O: Declared>(
    tx: &mut Tx<'_>,
    ports: &dyn Ports,
    admitted: &Admitted<O>,
    id: CaseId,
    lead: bool,
) -> Result<Case, Fault> {
    let missing = Fault::General(GeneralError::NotFound);
    let found = lock_row(tx, RowId::new(id.to_bytes())).await?;
    let found = found.filter(|case| {
        let leads = lead && !restricted(&case.kind) && admitted.holds("wallet.risk.lead");
        leads || admitted.holds(right(&case.kind))
    });
    let case = found.ok_or(missing)?;
    let (person, second) = staff(admitted)?;
    let persons: Vec<String> = [Some(person), second].into_iter().flatten().collect();
    let (own, related) = conflict(tx, &persons, &case.parties).await?;
    if own || case.kind == "insider" && hidden(tx, ports, &persons, &case).await? {
        return Err(Fault::General(GeneralError::NotFound));
    }
    let prepared = case
        .prepared_by
        .as_ref()
        .is_some_and(|p| persons.contains(p));
    if related || prepared {
        return Err(Fault::Own(RiskError::ConflictOfInterest));
    }
    Ok(case)
}

pub(crate) fn summary(case: &Case) -> Result<RiskCaseSummary, Fault> {
    let state = RiskCaseState::of(&case.state).ok_or(Fault::Damaged)?;
    Ok(RiskCaseSummary {
        case_id: case_id(case.id)?,
        kind: kind_of(&case.kind)?,
        queue: queue(&case.kind),
        state,
        subject_id: entity(case.shown_subject())?,
        assigned_to: case
            .assigned_to
            .as_deref()
            .map(StaffId::parse)
            .transpose()
            .map_err(|_| Fault::Damaged)?,
        due_at: case.due_at.0,
        etag: Token::parse(&case.revision.to_string()).map_err(|_| Fault::Damaged)?,
    })
}

/// Writes the case; the database refuses what a case may not become.
pub(crate) async fn save(
    tx: &mut Tx<'_>,
    case: &mut Case,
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
        case.limit,
    );
    tx.run::<SetCase>(params).await?;
    case.revision = case.revision.saturating_add(1);
    Ok(())
}
