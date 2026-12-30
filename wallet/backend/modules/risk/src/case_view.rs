// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `risk.ListCases` and `risk.GetCase`. These carry only the right to view, so the
//! restricted kinds are in neither, and a case about the person themselves is not there
//! for them (`RSK-084`, `RSK-092`).

use kit_contract::{Admitted, Code, EntityRef, Token};
use kit_db::{At, Context, RowId};
use kit_errors::GeneralError;
use kit_ids::{CaseId, PartyId, PrivateTextId, StaffId};

use crate::cases::{self, queue, staff};
use crate::fault::Fault;
use crate::once::{row, uuid};
use crate::queries::{EvidenceOf, LinksOf, ListCaseRows, ViewCase, ViewMore};
use crate::{
    GetCaseRequest, GetCaseResponse, ListCasesRequest, ListCasesResponse, RiskCase, RiskCaseKind,
    RiskCaseLink, RiskCaseRelation, RiskCaseResult, RiskCaseState, RiskCaseSummary, RiskEvidence,
    RiskEvidenceKind, RiskFilePart, RiskMeasure, RiskModule, op,
};

const VISIBLE: [&str; 5] = [
    "held_movement",
    "screening",
    "fraud",
    "customer_report",
    "rating",
];

type SummaryRow = (
    RowId,
    String,
    String,
    Option<String>,
    String,
    Option<String>,
    i32,
    At,
);

fn summary(row: &SummaryRow) -> Result<RiskCaseSummary, Fault> {
    let (id, kind, subject, party, state, assigned, revision, due) = row;
    let shown = match kind.as_str() {
        "screening" => party.as_deref().unwrap_or(subject),
        _ => subject,
    };
    Ok(RiskCaseSummary {
        case_id: cases::case_id(*id)?,
        kind: RiskCaseKind::of(kind).ok_or(Fault::Damaged)?,
        queue: queue(kind),
        state: RiskCaseState::of(state).ok_or(Fault::Damaged)?,
        subject_id: EntityRef::parse(shown).map_err(|_| Fault::Damaged)?,
        assigned_to: staff_id(assigned.as_deref())?,
        due_at: due.0,
        etag: Token::parse(&revision.to_string()).map_err(|_| Fault::Damaged)?,
    })
}

fn staff_id(text: Option<&str>) -> Result<Option<StaffId>, Fault> {
    let person = text.filter(|t| *t != "system");
    person
        .map(StaffId::parse)
        .transpose()
        .map_err(|_| Fault::Damaged)
}

impl RiskModule {
    pub(crate) async fn list(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListCases>,
        request: ListCasesRequest,
    ) -> Result<ListCasesResponse, Fault> {
        let (person, _) = staff(admitted)?;
        let kinds: Vec<String> = VISIBLE
            .iter()
            .filter(|k| request.kind.is_none_or(|asked| asked.code() == **k))
            .filter(|k| request.queue.is_none_or(|asked| queue(k) == asked))
            .map(|k| (*k).to_owned())
            .collect();
        let size = self.ports.settings().page(request.page_size);
        let after = request.page_token.as_ref();
        let after = after
            .map(|t| row(t.as_str()).ok_or(Fault::invalid("page_token")))
            .transpose()?;
        let state = request.state.map(RiskCaseState::code);
        let assigned = request.assigned_to.map(|s| s.to_string());
        let (person, kinds, assigned) = (&*person, &*kinds, assigned.as_deref());
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let params = (person, kinds, state, assigned, after, size);
                    rx.all::<ListCaseRows>(params).await.map_err(Fault::from)
                })
            })
            .await?;
        let full = i64::try_from(rows.len()).is_ok_and(|n| n == size);
        let next = rows.last().filter(|_| full).map(|r| uuid(r.0));
        Ok(ListCasesResponse {
            cases: rows.iter().map(summary).collect::<Result<_, _>>()?,
            next_page_token: next
                .map(|n| Token::parse(&n))
                .transpose()
                .map_err(|_| Fault::Damaged)?,
            as_of: self.clock.now(),
        })
    }

    pub(crate) async fn case_of_id(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetCase>,
        request: GetCaseRequest,
    ) -> Result<GetCaseResponse, Fault> {
        let (person, _) = staff(admitted)?;
        let id = RowId::new(request.case_id.to_bytes());
        let person = &*person;
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let Some(case) = rx.optional::<ViewCase>((id, person)).await? else {
                        return Ok(None);
                    };
                    let more = rx.optional::<ViewMore>((id,)).await?;
                    let evidence = rx.all::<EvidenceOf>((id,)).await?;
                    let links = rx.all::<LinksOf>((id,)).await?;
                    Ok::<_, Fault>(Some((case, more, evidence, links)))
                })
            })
            .await?;
        let (c, more, evidence, links) = found.ok_or(Fault::General(GeneralError::NotFound))?;
        let (parties, decided_by, paused, raised, result, measures, note) =
            more.ok_or(Fault::Damaged)?;
        let file = self.file_part(&request, &evidence).await?;
        let summary = summary(&(id, c.0, c.1, c.2, c.3, c.4, c.6, c.7))?;
        let case = RiskCase {
            summary,
            party_ids: parties
                .iter()
                .filter_map(|p| PartyId::parse(p).ok())
                .collect(),
            proposed_by: staff_id(c.5.as_deref())?,
            decided_by: staff_id(decided_by.as_deref())?,
            paused_since: paused.map(|p| p.0),
            raised_at: raised.map(|r| r.0),
            evidence: evidence_shown(evidence)?,
            links: links_shown(links)?,
            result: result.as_deref().and_then(RiskCaseResult::of),
            measures: measures.iter().filter_map(|m| RiskMeasure::of(m)).collect(),
            note_ref: note
                .as_deref()
                .map(PrivateTextId::parse)
                .transpose()
                .map_err(|_| Fault::Damaged)?,
            authority_by: None,
        };
        Ok(GetCaseResponse { case, file })
    }

    /// One part of a file, if it is a file of this case.
    async fn file_part(
        &self,
        request: &GetCaseRequest,
        evidence: &[EvidenceRow],
    ) -> Result<Option<RiskFilePart>, Fault> {
        let Some(file) = &request.file_id else {
            return Ok(None);
        };
        let reference = file.as_str();
        let missing = Fault::General(GeneralError::NotFound);
        // Only a file of this case is read.
        if !evidence.iter().any(|e| e.1 == reference) {
            return Err(missing);
        }
        let position = request.position.unwrap_or(0);
        let part = self.ports.read_file(reference, position).await;
        Ok(Some(part.ok_or(missing)?))
    }
}

/// Kind, reference, who added it and when.
type EvidenceRow = (String, String, String, At);

fn evidence_shown(rows: Vec<EvidenceRow>) -> Result<Vec<RiskEvidence>, Fault> {
    let shown = rows.into_iter().map(|(kind, reference, by, at)| {
        Ok(RiskEvidence {
            kind: RiskEvidenceKind::of(&kind).ok_or(Fault::Damaged)?,
            reference: Code::parse(&reference).map_err(|_| Fault::Damaged)?,
            added_by: EntityRef::parse(&by).map_err(|_| Fault::Damaged)?,
            added_at: at.0,
        })
    });
    shown.collect()
}

fn links_shown(rows: Vec<(RowId, String)>) -> Result<Vec<RiskCaseLink>, Fault> {
    let shown = rows.into_iter().map(|(other, relation)| {
        Ok(RiskCaseLink {
            case_id: CaseId::from_bytes(*other.as_bytes()).map_err(|_| Fault::Damaged)?,
            relation: RiskCaseRelation::of(&relation).ok_or(Fault::Damaged)?,
        })
    });
    shown.collect()
}
