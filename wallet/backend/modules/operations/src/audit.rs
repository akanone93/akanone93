// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `ops.ListAudit` and `ops.VerifyAudit` (`OPS-072`, `OPS-075`, `OPS-077`, `OPS-078`).

use kit_contract::{Admitted, Code, EntityRef, Principal, Token};
use kit_db::{Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{AuditEntryId, Instant};

use crate::fault::{DAMAGED, Fault};
use crate::module::OpsModule;
use crate::peers::{Peers, Root};
use crate::queries::{AuditCursor, AuditHashes, ListAuditRows, VerifyChain};
use crate::{
    ListAuditRequest, ListAuditResponse, OpsAuditEntry, VerifyAuditRequest, VerifyAuditResponse, op,
};

const PAGE: usize = 100;
/// The most entries that one call verifies.
const SPAN: i64 = 10_000;
const LIST: &str = "ops.ListAudit";

/// What the holder of these rights may see.
fn allowed(principal: &Principal) -> Vec<String> {
    let signed = principal.evidence().signed();
    let mut seen = vec![String::new()];
    for (right, word) in [
        ("wallet.risk.aml", "aml"),
        ("wallet.risk.insider", "insider"),
    ] {
        if signed.is_some_and(|s| s.holds(right)) {
            seen.push(word.to_owned());
        }
    }
    seen
}

#[derive(Clone)]
struct Filter {
    seen: Vec<String>,
    party: String,
    texts: [Option<String>; 6],
    from: Option<i64>,
    until: Option<i64>,
    cursor: Option<String>,
}

type Row = (
    String,
    i64,
    String,
    String,
    Vec<String>,
    Option<String>,
    String,
);

fn entry_of(row: Row) -> Result<OpsAuditEntry, Fault> {
    let (id, at, actor, action, subjects, reason, result) = row;
    let code = |text: &str| Code::parse(text).map_err(|_| DAMAGED);
    Ok(OpsAuditEntry {
        audit_id: AuditEntryId::parse(&id).map_err(|_| DAMAGED)?,
        // The number would show that an entry was left out (`OPS-078`).
        seq: 0,
        at: Instant::from_unix_millis(at).map_err(|_| DAMAGED)?,
        actor_id: code(&actor)?,
        action: code(&action)?,
        subject_ids: subjects
            .iter()
            .filter_map(|s| EntityRef::parse(s).ok())
            .collect(),
        reason_code: reason.as_deref().map(code).transpose()?,
        result: code(&result)?,
    })
}

async fn rows(context: &mut Context, filter: Filter) -> Result<Vec<Row>, Fault> {
    context
        .read_boxed(|rx| {
            let filter = filter.clone();
            Box::pin(async move {
                let before = match &filter.cursor {
                    Some(id) => {
                        let found = rx.optional::<AuditCursor>((id, &filter.seen)).await?;
                        let invalid = GeneralError::InvalidRequest { field: "cursor" };
                        Some(found.ok_or(Fault::General(invalid))?.0)
                    }
                    None => None,
                };
                let [actor, subject, role, action, result, reason] = &filter.texts;
                let params = (
                    filter.seen.as_slice(),
                    filter.party.as_str(),
                    actor.as_deref(),
                    subject.as_deref(),
                    role.as_deref(),
                    action.as_deref(),
                    result.as_deref(),
                    reason.as_deref(),
                    filter.from,
                    filter.until,
                    before,
                );
                Ok::<_, Fault>(rx.all::<ListAuditRows>(params).await?)
            })
        })
        .await
}

impl<P: Peers> OpsModule<P> {
    pub(crate) async fn audit_list(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::ListAudit>,
        request: ListAuditRequest,
    ) -> Result<ListAuditResponse, Fault> {
        let principal = admitted.principal();
        let person = principal
            .staff_id()
            .ok_or(Fault::General(GeneralError::NotAllowed))?;
        // Entries that concern a customer are read only inside a view of that customer.
        let party = match request.party_id {
            Some(party) => {
                self.require_view(context, person, party).await?;
                let entry = self.entry(principal, LIST, None).reason("party");
                self.open_to(context, principal, person, party, &entry)
                    .await?;
                Some(party)
            }
            None => None,
        };
        let text = |code: &Option<Code>| code.as_ref().map(|c| c.as_str().to_owned());
        let filter = Filter {
            seen: allowed(principal),
            party: party.map_or_else(String::new, |p| p.to_string()),
            texts: [
                text(&request.actor_id),
                request.subject_id.as_ref().map(ToString::to_string),
                text(&request.role),
                text(&request.action),
                text(&request.result),
                text(&request.reason_code),
            ],
            from: request.from.map(Instant::unix_millis),
            until: request.until.map(Instant::unix_millis),
            cursor: request.cursor.as_ref().map(|c| c.as_str().to_owned()),
        };
        let mut found = rows(context, filter).await?;
        let more = found.len() > PAGE;
        found.truncate(PAGE);
        let next_cursor = match found.last() {
            Some(last) if more => Some(Token::parse(&last.0).map_err(|_| DAMAGED)?),
            _ => None,
        };
        let entries = found.into_iter().map(entry_of).collect::<Result<_, _>>()?;
        let role = self.peers.role_of(principal, person, &[]).await?;
        let searched = self.entry(principal, LIST, role.as_ref()).party(party);
        let boundary = Boundary::new("ops.AuditList", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        context
            .transaction_boxed(Cause::operation(LIST), |tx| {
                let searched = searched.clone();
                Box::pin(async move { searched.write(tx).await })
            })
            .await?;
        Ok(ListAuditResponse {
            entries,
            next_cursor,
        })
    }

    /// Compares the entries of a range with their own chain and with the roots that the
    /// watch holds. What no root covers yet is unknown, never intact.
    pub(crate) async fn audit_verify(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::VerifyAudit>,
        request: VerifyAuditRequest,
    ) -> Result<VerifyAuditResponse, Fault> {
        let invalid = Fault::General(GeneralError::InvalidRequest { field: "to_seq" });
        let from = i64::try_from(request.from_seq).ok().filter(|f| *f >= 1);
        let to = i64::try_from(request.to_seq).ok();
        let (Some(from), Some(to)) = (from, to) else {
            return Err(invalid);
        };
        if to < from || to.saturating_sub(from) >= SPAN {
            return Err(invalid);
        }
        let principal = admitted.principal();
        let roots = self
            .peers
            .witnessed(principal, request.from_seq, request.to_seq)
            .await?;
        let covering = roots
            .iter()
            .filter_map(|r| i64::try_from(r.seq).ok())
            .filter(|seq| *seq >= to && seq.saturating_sub(from) < SPAN.saturating_mul(2))
            .min();
        let end = covering.unwrap_or(to);
        let seqs: Vec<i64> = roots
            .iter()
            .filter_map(|r| i64::try_from(r.seq).ok())
            .filter(|seq| (from..=end).contains(seq))
            .collect();
        let (checked, broken, hashes) = context
            .read_boxed(|rx| {
                let seqs = seqs.clone();
                Box::pin(async move {
                    let found = rx.optional::<VerifyChain>((from, end, to)).await?;
                    let (checked, broken) = found.ok_or(DAMAGED)?;
                    let hashes = rx.all::<AuditHashes>((&seqs,)).await?;
                    Ok::<_, Fault>((checked, broken, hashes))
                })
            })
            .await?;
        let differs = |root: &&Root| {
            let seq = i64::try_from(root.seq).unwrap_or(i64::MAX);
            seqs.contains(&seq)
                && !hashes
                    .iter()
                    .any(|(at, hash)| *at == seq && hash[..] == root.hash[..])
        };
        let broken = broken
            .map(|millis| Instant::from_unix_millis(millis).map_err(|_| DAMAGED))
            .transpose()?;
        let witnessed = roots.iter().filter(differs).map(|r| r.minute);
        let first = witnessed.chain(broken).min_by_key(|at| at.unix_millis());
        let wanted = to.saturating_sub(from).saturating_add(1);
        if first.is_none() && checked == wanted && covering.is_none() {
            let after = core::time::Duration::from_secs(60);
            return Err(Fault::General(GeneralError::DependencyUnavailable {
                after,
            }));
        }
        Ok(VerifyAuditResponse {
            intact: first.is_none() && checked == wanted,
            checked: u64::try_from(checked).map_err(|_| DAMAGED)?,
            first_minute: first,
        })
    }
}
