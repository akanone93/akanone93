// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Bulk actions (`OPS-103`, `OPS-104`): the rows are fixed when they are prepared, two
//! persons stand behind them, and each row is applied once under a key of its own.

use kit_contract::{Admitted, Base64, Code, Principal, UuidText, Wire};
use kit_db::{Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, StaffId};

use crate::access::closed;
use crate::fault::{DAMAGED, Fault};
use crate::files::{base64, hex};
use crate::module::OpsModule;
use crate::once::{Once, row};
use crate::peers::StaffAct;
use crate::peers::{ActFault, ActionCall, Peers};
use crate::queries::{
    AddBulk, AddBulkRows, ApproveBulkRow, BulkResults, BulkRows, FinishBulk, ListBulkRows,
    PendingRows, ReadBulk, SetBulkRow,
};
use crate::sensitive::row_of;
use crate::tick::Pending;
use crate::view::{staff_of, uuid};
use crate::{
    ApproveBulkRequest, ApproveBulkResponse, GetBulkRequest, GetBulkResponse, ListBulkRequest,
    ListBulkResponse, OpsBulk, OpsBulkRow, OpsError, PrepareBulkRequest, PrepareBulkResponse, op,
};

const PREPARE: &str = "ops.PrepareBulk";
const APPROVE: &str = "ops.ApproveBulk";

fn invalid(field: &'static str) -> Fault {
    Fault::General(GeneralError::InvalidRequest { field })
}

/// The rows of a file: one `subject,party` on each line, no subject twice.
fn lines(file: &[u8], max: usize) -> Result<(Vec<String>, Vec<PartyId>), Fault> {
    let text = std::str::from_utf8(file).map_err(|_| invalid("file"))?;
    let mut subjects: Vec<String> = Vec::new();
    let mut parties = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for line in text.lines() {
        let (subject, party) = line.split_once(',').ok_or_else(|| invalid("file"))?;
        let subject = kit_contract::EntityRef::parse(subject).map_err(|_| invalid("file"))?;
        if !seen.insert(subject.to_string()) || subjects.len() >= max {
            return Err(invalid("file"));
        }
        subjects.push(subject.to_string());
        parties.push(PartyId::parse(party).map_err(|_| invalid("file"))?);
    }
    if subjects.is_empty() {
        return Err(invalid("file"));
    }
    Ok((subjects, parties))
}

type Found = (RowId, String, String, i16, i32, String, String, i64, i64);

fn bulk_of(found: &Found) -> Result<OpsBulk, Fault> {
    let count = |n: i64| u64::try_from(n).map_err(|_| DAMAGED);
    Ok(OpsBulk {
        bulk_id: uuid(*found.0.as_bytes())?,
        action: Code::parse(&found.2).map_err(|_| DAMAGED)?,
        rows: count(i64::from(found.4))?,
        done: count(found.7)?,
        failed: count(found.8)?,
        state: Code::parse(&found.6).map_err(|_| DAMAGED)?,
    })
}

impl<P: Peers> OpsModule<P> {
    async fn bulk_row_of(&self, context: &mut Context, id: RowId) -> Result<Found, Fault> {
        let found = context
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<ReadBulk>((id,)).await?) })
            })
            .await?;
        found.ok_or(Fault::General(GeneralError::NotFound))
    }

    /// Refuses the whole where one line concerns a record that is closed to the person.
    async fn every_line_open(
        &self,
        context: &mut Context,
        principal: &Principal,
        person: StaffId,
        parties: &[PartyId],
    ) -> Result<(), Fault> {
        let shut = closed(&*self.peers, context, principal, person, parties).await?;
        match shut.first() {
            Some((party, _)) => {
                let entry = self.entry(principal, PREPARE, None);
                self.open_to(context, principal, person, *party, &entry)
                    .await
            }
            None => Ok(()),
        }
    }

    pub(crate) async fn bulk_prepare(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::PrepareBulk>,
        request: PrepareBulkRequest,
    ) -> Result<PrepareBulkResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let once = Once::of(&*self.peers, admitted, &request)?;
        let boundary = Boundary::new("ops.BulkPrepare", "store2", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let kept = context
            .transaction_boxed(Cause::operation(PREPARE), |tx| {
                let once = once.clone();
                Box::pin(async move { once.answer::<PrepareBulkResponse>(tx).await })
            })
            .await?;
        if let Some(first) = kept {
            return Ok(first);
        }
        let &(action, preparers, approvers, class) =
            row_of(request.action.as_str()).ok_or_else(|| invalid("action"))?;
        // An action that nobody approves alone has nobody to approve it in bulk.
        if approvers.is_empty() {
            return Err(invalid("action"));
        }
        let role = self.role_among(principal, person, preparers).await?;
        if !preparers.contains(&role.as_str()) {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        let file = self
            .peers
            .bulk_file(principal, request.file.as_str())
            .await?;
        let digest = self.peers.digest(&file);
        if hex(&digest) != request.file_hash.as_str() {
            return Err(Fault::Own(OpsError::ProposalStale));
        }
        let max = self.peers.bulk_max_rows().clamp(1, 100_000);
        let (subjects, parties) = lines(&file, usize::try_from(max).unwrap_or(0))?;
        self.every_line_open(context, principal, person, &parties)
            .await?;
        let persons: std::collections::BTreeSet<String> =
            parties.iter().map(ToString::to_string).collect();
        let many = persons.len() > usize::try_from(self.peers.persons_step()).unwrap_or(0);
        let class = if many { class.max(3) } else { class.max(2) };
        let id = RowId::new(self.fresh());
        let bulk_id = uuid(*id.as_bytes())?;
        let key = admitted.key().map(ToString::to_string).ok_or(DAMAGED)?;
        // What is signed: the hash of the file and the number of its rows.
        let signed = format!("{}:{:0>8}", hex(&digest), subjects.len());
        let signed = Base64::parse(&base64(signed.as_bytes()));
        let signed = signed.map_err(|_| DAMAGED)?;
        let call = ActionCall {
            action,
            class,
            subject: &bulk_id.to_string(),
            party: None,
            change: None,
            content: Some(&signed),
            key: &key,
            reason: request.reason.as_str(),
        };
        let change = self.peers.prepare_change(principal, call).await?;
        let parties: Vec<String> = parties.iter().map(ToString::to_string).collect();
        let count = i32::try_from(subjects.len()).map_err(|_| DAMAGED)?;
        let entry = self
            .entry(principal, PREPARE, Some(&role))
            .subject(&bulk_id)
            .reason(request.reason.as_str());
        let (preparer, change) = (person.to_string(), change.to_string());
        let boundary = Boundary::new("ops.BulkPrepare", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        context
            .transaction_boxed(Cause::operation(PREPARE), |tx| {
                let (once, entry) = (once.clone(), entry.clone());
                let (preparer, change) = (preparer.clone(), change.clone());
                let (subjects, parties) = (subjects.clone(), parties.clone());
                Box::pin(async move {
                    if let Some(first) = once.answer(tx).await? {
                        return Ok(first);
                    }
                    let values = (id, &*preparer, action, class, &digest[..], count, &*change);
                    tx.run::<AddBulk>(values).await?;
                    tx.run::<AddBulkRows>((id, &subjects[..], &parties[..]))
                        .await?;
                    entry.write(tx).await?;
                    let found = tx.optional::<ReadBulk>((id,)).await?.ok_or(DAMAGED)?;
                    let answer = PrepareBulkResponse {
                        bulk: bulk_of(&found)?,
                    };
                    once.keep(tx, Some(&answer.write().to_string())).await?;
                    Ok::<_, Fault>(answer)
                })
            })
            .await
    }

    /// Applies the rows that are still open, up to 500. `false` where one got no answer or
    /// rows are left.
    pub(crate) async fn bulk_apply(
        &self,
        context: &mut Context,
        principal: &Principal,
        id: RowId,
    ) -> Result<bool, Fault> {
        let found = self.bulk_row_of(context, id).await?;
        if found.6 != "approved" {
            return Ok(true);
        }
        let &(action, _, _, _) = row_of(&found.2).ok_or(DAMAGED)?;
        let rows = context
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<PendingRows>((id,)).await?) })
            })
            .await?;
        let bulk = uuid(*id.as_bytes())?.to_string();
        for (line, subject, party) in rows {
            let key = format!("{bulk}:{line}");
            let call = ActionCall {
                action,
                class: found.3,
                subject: &subject,
                party: Some(PartyId::parse(&party).map_err(|_| DAMAGED)?),
                change: Some(&found.5),
                content: None,
                key: &key,
                reason: "bulk",
            };
            let result = match self.peers.act(principal, call).await {
                Ok(()) => "done".to_owned(),
                Err(ActFault::Refused(refused)) => refused.failure.code().to_string(),
                Err(ActFault::Lost) => return Ok(false),
            };
            let entry = self
                .entry(principal, APPROVE, None)
                .subject(&subject)
                .party(call.party);
            let entry = match result.as_str() {
                "done" => entry,
                code => entry.refused(code),
            };
            let boundary = Boundary::new("ops.BulkApply", "store2", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            context
                .transaction_boxed(Cause::operation(APPROVE), |tx| {
                    let (entry, result) = (entry.clone(), result.clone());
                    Box::pin(async move {
                        if tx.run::<SetBulkRow>((id, line, &result)).await? == 1 {
                            entry.write(tx).await?;
                        }
                        Ok::<_, Fault>(())
                    })
                })
                .await?;
        }
        let boundary = Boundary::new("ops.BulkApply", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let finished = context
            .transaction_boxed(Cause::operation(APPROVE), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.run::<FinishBulk>((id,)).await?) })
            })
            .await?;
        Ok(finished == 1)
    }

    pub(crate) async fn bulk_approve(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::ApproveBulk>,
        request: ApproveBulkRequest,
    ) -> Result<ApproveBulkResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let once = Once::of(&*self.peers, admitted, &request)?;
        self.mark(context, APPROVE, once).await?;
        let id = row(&request.bulk_id.to_string()).ok_or(DAMAGED)?;
        let found = self.bulk_row_of(context, id).await?;
        if found.1 == person.to_string() {
            return Err(Fault::Own(OpsError::OwnDecision));
        }
        let &(_, _, approvers, _) = row_of(&found.2).ok_or(DAMAGED)?;
        let role = self.role_among(principal, person, approvers).await?;
        if !approvers.contains(&role.as_str()) {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        if found.5 != request.change_id.to_string() {
            return Err(Fault::Own(OpsError::ProposalStale));
        }
        // Whoever starts or resumes the work may touch every line, whatever the state.
        let all = context
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<BulkRows>((id,)).await?) })
            })
            .await?;
        let parties = all
            .iter()
            .map(|(_, _, party)| PartyId::parse(party).map_err(|_| DAMAGED))
            .collect::<Result<Vec<_>, _>>()?;
        if parties.len() != usize::try_from(found.4).unwrap_or(0) {
            return Err(DAMAGED);
        }
        self.every_line_open(context, principal, person, &parties)
            .await?;
        let subject = request.bulk_id.to_string();
        let act = StaffAct {
            action: APPROVE,
            subject: &subject,
            key: &subject,
        };
        self.cleared(context, principal, act, APPROVE).await?;
        if found.6 == "prepared" {
            let entry = self
                .entry(principal, APPROVE, Some(&role))
                .subject(&request.bulk_id)
                .reason(request.reason.as_str());
            let approver = person.to_string();
            let boundary = Boundary::new("ops.BulkApprove", "store", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            context
                .transaction_boxed(Cause::operation(APPROVE), |tx| {
                    let (entry, approver) = (entry.clone(), approver.clone());
                    Box::pin(async move {
                        if tx.run::<ApproveBulkRow>((id, &approver)).await? == 1 {
                            entry.write(tx).await?;
                        }
                        Ok::<_, Fault>(())
                    })
                })
                .await?;
        }
        if !self.bulk_apply(context, principal, id).await? {
            self.later(principal, Pending::Bulk(id));
        }
        let now = self.bulk_row_of(context, id).await?;
        Ok(ApproveBulkResponse {
            bulk: bulk_of(&now)?,
        })
    }

    pub(crate) async fn bulk_list(
        &self,
        context: &mut Context,
        _: &Admitted<op::ListBulk>,
        request: ListBulkRequest,
    ) -> Result<ListBulkResponse, Fault> {
        let after = match &request.cursor {
            Some(cursor) => row(cursor.as_str()).ok_or_else(|| invalid("cursor"))?,
            None => RowId::new([0; 16]),
        };
        let rows = context
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<ListBulkRows>((after,)).await?) })
            })
            .await?;
        let next = rows.get(49).map(|r| uuid(*r.0.as_bytes())).transpose()?;
        Ok(ListBulkResponse {
            bulks: rows.iter().map(bulk_of).collect::<Result<_, _>>()?,
            next_cursor: next
                .map(|id: UuidText| kit_contract::Token::parse(&id.to_string()))
                .transpose()
                .map_err(|_| DAMAGED)?,
        })
    }

    pub(crate) async fn bulk_get(
        &self,
        context: &mut Context,
        _: &Admitted<op::GetBulk>,
        request: GetBulkRequest,
    ) -> Result<GetBulkResponse, Fault> {
        let id = row(&request.bulk_id.to_string()).ok_or(DAMAGED)?;
        let found = self.bulk_row_of(context, id).await?;
        let rows = context
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<BulkResults>((id,)).await?) })
            })
            .await?;
        Ok(GetBulkResponse {
            bulk: bulk_of(&found)?,
            rows: rows
                .into_iter()
                .map(|(line, result)| {
                    Ok(OpsBulkRow {
                        row: u64::try_from(line).map_err(|_| DAMAGED)?,
                        result: Code::parse(&result).map_err(|_| DAMAGED)?,
                    })
                })
                .collect::<Result<_, Fault>>()?,
        })
    }
}
