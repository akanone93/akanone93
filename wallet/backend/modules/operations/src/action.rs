// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Actions of staff on a customer (`OPS-030` to `OPS-036`). This module writes no data of
//! another one: it asks the owner, with the pass of the person.

use kit_contract::{Admitted, Base64, Principal, UuidText, Wire};
use kit_db::{Cause, Context, RowId};
use kit_errors::GeneralError;
use kit_ids::{PartyId, StaffChangeId, StaffId};

use crate::access::closed;
use crate::entry::{Entry, restriction};
use crate::fault::{DAMAGED, Fault};
use crate::module::OpsModule;
use crate::once::{Once, row};
use crate::peers::{ActFault, ActionCall, Peers};
use crate::queries::{ActionById, ActionByKey, ClaimedItem, MoveAction, NewAction};
use crate::sensitive::{self, row_of};
use crate::tick::Pending;
use crate::view::{staff_of, uuid};
use crate::{
    ApproveActionRequest, ApproveActionResponse, OpsError, PrepareActionRequest,
    PrepareActionResponse, RejectActionRequest, RejectActionResponse, op,
};

const PREPARE: &str = "ops.PrepareAction";
const APPROVE: &str = "ops.ApproveAction";
const REJECT: &str = "ops.RejectAction";
/// How often a lost answer is asked for again within one request (`OPS-035`).
const TRIES: u32 = 3;

fn not_allowed() -> Fault {
    Fault::General(GeneralError::NotAllowed)
}

fn invalid(field: &'static str) -> Fault {
    Fault::General(GeneralError::InvalidRequest { field })
}

/// An action as it is kept.
#[derive(Clone)]
struct Kept {
    id: RowId,
    spec: &'static sensitive::Row,
    subject: String,
    party: Option<PartyId>,
    preparer: String,
    key: String,
    reason: String,
    change: Option<String>,
    mark: Vec<u8>,
    state: String,
}

type Stored = (
    RowId,
    String,
    String,
    String,
    i16,
    String,
    RowId,
    String,
    Option<String>,
    Vec<u8>,
    String,
);

fn kept(stored: Stored) -> Result<Kept, Fault> {
    let (id, action, subject, party, _, preparer, key, reason, change, mark, state) = stored;
    Ok(Kept {
        id,
        spec: row_of(&action).ok_or(DAMAGED)?,
        subject,
        party: PartyId::parse(&party).ok(),
        preparer,
        key: uuid(*key.as_bytes())?.to_string(),
        reason,
        change,
        mark,
        state,
    })
}

/// Where the action was offered from, and whom it concerns (`OPS-030`).
struct Source {
    view: Option<RowId>,
    item: Option<String>,
    party: Option<PartyId>,
    restriction: &'static str,
}

impl<P: Peers> OpsModule<P> {
    async fn by_key(
        &self,
        context: &mut Context,
        preparer: &str,
        key: RowId,
    ) -> Result<Option<Kept>, Fault> {
        let preparer = preparer.to_owned();
        let found = context
            .read_boxed(|rx| {
                let preparer = preparer.clone();
                Box::pin(async move {
                    let row = rx.optional::<ActionByKey>((&preparer, key)).await?;
                    Ok::<_, Fault>(row)
                })
            })
            .await?;
        found.map(kept).transpose()
    }

    async fn by_id(&self, context: &mut Context, id: &UuidText) -> Result<Kept, Fault> {
        let id = row(&id.to_string()).ok_or(DAMAGED)?;
        let found = context
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<ActionById>((id,)).await?) })
            })
            .await?;
        kept(found.ok_or(Fault::General(GeneralError::NotFound))?)
    }

    /// A live view of the person, or an item that the person has claimed; exactly one.
    async fn source(
        &self,
        context: &mut Context,
        person: StaffId,
        request: &PrepareActionRequest,
        entry: &Entry,
    ) -> Result<Source, Fault> {
        match (&request.view_id, &request.item_id) {
            (Some(view), None) => {
                let live = self.live_view(context, person, view, entry).await?;
                let subject = PartyId::parse(&request.subject_id.to_string()).ok();
                if subject.is_some_and(|subject| subject != live.party) {
                    return Err(invalid("subject_id"));
                }
                Ok(Source {
                    view: Some(live.id),
                    item: None,
                    party: Some(live.party),
                    restriction: live.restriction,
                })
            }
            (None, Some(item)) => {
                let (id, staff) = (item.as_str().to_owned(), person.to_string());
                let idle = self.idle_seconds();
                let found = context
                    .read_boxed(|rx| {
                        let (id, staff) = (id.clone(), staff.clone());
                        Box::pin(async move {
                            let row = rx.optional::<ClaimedItem>((&id, &staff, idle)).await?;
                            Ok::<_, Fault>(row)
                        })
                    })
                    .await?;
                let (subject, party, kind, reason) = found.ok_or_else(not_allowed)?;
                let asked = request.subject_id.to_string();
                if asked != subject && Some(&asked) != party.as_ref() {
                    return Err(invalid("subject_id"));
                }
                let party = party
                    .map(|p| PartyId::parse(&p).map_err(|_| DAMAGED))
                    .transpose()?;
                Ok(Source {
                    view: None,
                    item: Some(id),
                    party,
                    restriction: restriction(&kind, &reason),
                })
            }
            _ => Err(invalid("view_id")),
        }
    }

    /// The closed records, again at every step. An action that only stops asks nothing of
    /// risk, which was asked when its view or claim began, so that it works without it
    /// (`OPS-036`).
    async fn still_open(
        &self,
        context: &mut Context,
        principal: &Principal,
        person: StaffId,
        party: Option<PartyId>,
        class: i16,
        entry: &Entry,
    ) -> Result<(), Fault> {
        let Some(party) = party else {
            return Ok(());
        };
        if class > 0 {
            return self.open_to(context, principal, person, party, entry).await;
        }
        let checked = closed(&*self.peers, context, principal, person, &[party]).await;
        match checked {
            // The own links are asked before risk: a failure after them is of risk alone.
            Err(Fault::General(GeneralError::DependencyUnavailable { .. })) => Ok(()),
            Err(fault) => Err(fault),
            Ok(shut) if shut.is_empty() => Ok(()),
            Ok(_) => self.open_to(context, principal, person, party, entry).await,
        }
    }

    pub(crate) async fn prepare(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::PrepareAction>,
        request: PrepareActionRequest,
    ) -> Result<PrepareActionResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let once = Once::of(&*self.peers, admitted, &request)?;
        let spec = row_of(request.action.as_str()).ok_or_else(|| invalid("action"))?;
        let &(_, preparers, _, class) = spec;
        let role = self.role(principal, person).await?;
        let subject = request.subject_id.to_string();
        let entry = self
            .entry(principal, PREPARE, Some(&role))
            .reason(request.reason.as_str())
            .subject(&subject);
        if !preparers.contains(&role.as_str()) {
            self.log(context, entry.refused("WLT-0005")).await?;
            return Err(not_allowed());
        }
        let key = row(&request.idempotency.to_string()).ok_or_else(|| invalid("idempotency"))?;
        let staff = person.to_string();
        let before = self.by_key(context, &staff, key).await?;
        let repeat = before.is_some();
        let kept = if let Some(kept) = before {
            // Marks the key: the same key with other content ends here.
            self.mark(context, PREPARE, once).await?;
            self.still_open(context, principal, person, kept.party, class, &entry)
                .await?;
            kept
        } else {
            let source = self.source(context, person, &request, &entry).await?;
            self.still_open(context, principal, person, source.party, class, &entry)
                .await?;
            self.create(context, admitted, &request, spec, source, once, entry)
                .await?
        };
        // Class S1 has no second person: the repeat after the signature carries it out.
        let done = match (class, repeat) {
            (0, _) => {
                let asked = Some(&request.content);
                self.execute(context, principal, &kept, None, asked, PREPARE)
                    .await?
            }
            (1, true) => {
                self.unchanged(context, principal, &kept).await?;
                self.execute(context, principal, &kept, None, None, PREPARE)
                    .await?
            }
            _ => kept.state == "done",
        };
        Ok(PrepareActionResponse {
            action_id: uuid(*kept.id.as_bytes())?,
            change_id: kept
                .change
                .as_deref()
                .map(|c| StaffChangeId::parse(c).map_err(|_| DAMAGED))
                .transpose()?,
            done,
        })
    }

    async fn mark(
        &self,
        context: &mut Context,
        operation: &'static str,
        once: Once,
    ) -> Result<(), Fault> {
        context
            .transaction_boxed(Cause::operation(operation), |tx| {
                let once = once.clone();
                Box::pin(async move { once.mark_only(tx).await.map(|_| ()) })
            })
            .await
    }

    #[expect(clippy::too_many_arguments, reason = "the parts of one new row")]
    async fn create(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::PrepareAction>,
        request: &PrepareActionRequest,
        spec: &'static sensitive::Row,
        source: Source,
        once: Once,
        entry: Entry,
    ) -> Result<Kept, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?.to_string();
        let &(action, _, _, class) = spec;
        let subject = request.subject_id.to_string();
        let key_text = request.idempotency.to_string();
        let key = row(&key_text).ok_or(DAMAGED)?;
        let written = request.content.write().to_string();
        let content_mark = self.peers.content_mark(written.as_bytes()).to_vec();
        let (mark, change) = if class == 0 {
            (Vec::new(), None)
        } else {
            let mark = self.peers.state_of(principal, action, &subject).await?;
            let call = ActionCall {
                action,
                class,
                subject: &subject,
                party: source.party,
                change: None,
                content: Some(&request.content),
                key: &key_text,
                reason: request.reason.as_str(),
            };
            let change = self.peers.prepare_change(principal, call).await?;
            (mark.to_vec(), Some(change.to_string()))
        };
        let id = RowId::new(self.fresh());
        let party = source.party.map_or_else(String::new, |p| p.to_string());
        let entry = entry
            .party(source.party)
            .restricted(source.restriction)
            .subject(&uuid(*id.as_bytes())?);
        let (view, item) = (source.view, source.item);
        let reason = request.reason.as_str().to_owned();
        context
            .transaction_boxed(Cause::operation(PREPARE), |tx| {
                let (once, entry, item) = (once.clone(), entry.clone(), item.clone());
                let (subject, party, person) = (subject.clone(), party.clone(), person.clone());
                let (reason, change) = (reason.clone(), change.clone());
                let (mark, content_mark) = (mark.clone(), content_mark.clone());
                Box::pin(async move {
                    once.mark_only(tx).await?;
                    let values = (
                        id,
                        action,
                        &*subject,
                        &*party,
                        view,
                        item.as_deref(),
                        class,
                        &*person,
                        key,
                        &*reason,
                        change.as_deref(),
                        &mark[..],
                        &content_mark[..],
                    );
                    if tx.run::<NewAction>(values).await? == 1 {
                        entry.write(tx).await?;
                    }
                    Ok::<_, Fault>(())
                })
            })
            .await?;
        let staff = staff_of(principal)?.to_string();
        self.by_key(context, &staff, key).await?.ok_or(DAMAGED)
    }

    /// The preparer may still prepare it, and the subject is as it was (`OPS-032`).
    async fn unchanged(
        &self,
        context: &mut Context,
        principal: &Principal,
        kept: &Kept,
    ) -> Result<(), Fault> {
        if kept.state == "stale" {
            return Err(Fault::Own(OpsError::ProposalStale));
        }
        if kept.state != "prepared" {
            return Ok(());
        }
        let preparer = StaffId::parse(&kept.preparer).map_err(|_| DAMAGED)?;
        let role = self.role(principal, preparer).await?;
        let now = self
            .peers
            .state_of(principal, kept.spec.0, &kept.subject)
            .await?;
        if kept.spec.1.contains(&role.as_str()) && kept.mark[..] == now[..] {
            return Ok(());
        }
        let entry = self
            .entry(principal, "ops.ActionStale", None)
            .party(kept.party)
            .subject(&kept.subject)
            .refused("WLT-2509");
        self.shift(context, kept, "prepared", "stale", None, None, entry)
            .await?;
        if let Some(change) = &kept.change {
            self.peers.end_change(principal, change).await?;
        }
        self.peers.alert(preparer, "WLT-2509").await;
        Err(Fault::Own(OpsError::ProposalStale))
    }

    /// Moves the action from one state to the next, with its entry. `false` where it was
    /// not in the first state any more.
    #[expect(clippy::too_many_arguments, reason = "one change of one row")]
    async fn shift(
        &self,
        context: &mut Context,
        kept: &Kept,
        from: &'static str,
        to: &'static str,
        approver: Option<String>,
        refusal: Option<String>,
        entry: Entry,
    ) -> Result<bool, Fault> {
        let id = kept.id;
        context
            .transaction_boxed(Cause::operation("ops.Action"), |tx| {
                let (approver, refusal) = (approver.clone(), refusal.clone());
                let entry = entry.clone();
                Box::pin(async move {
                    let values = (id, from, to, approver.as_deref(), refusal.as_deref());
                    let moved = tx.run::<MoveAction>(values).await? == 1;
                    if moved {
                        entry.write(tx).await?;
                    }
                    Ok::<_, Fault>(moved)
                })
            })
            .await
    }

    /// Asks the owner, under the one key of the action. `true` only for a certain success.
    async fn execute(
        &self,
        context: &mut Context,
        principal: &Principal,
        kept: &Kept,
        approver: Option<StaffId>,
        given: Option<&Base64>,
        operation: &'static str,
    ) -> Result<bool, Fault> {
        match kept.state.as_str() {
            "done" => return Ok(true),
            "rejected" | "stale" => return Err(Fault::Own(OpsError::ProposalStale)),
            _ => {}
        }
        let entry = || {
            self.entry(principal, operation, None)
                .party(kept.party)
                .subject(&kept.subject)
                .reason(&kept.reason)
        };
        let approver = approver.map(|a| a.to_string());
        self.shift(context, kept, "prepared", "sent", approver, None, entry())
            .await?;
        let call = ActionCall {
            action: kept.spec.0,
            class: kept.spec.3,
            subject: &kept.subject,
            party: kept.party,
            change: kept.change.as_deref(),
            content: given,
            key: &kept.key,
            reason: &kept.reason,
        };
        for _ in 0..TRIES {
            match self.peers.act(principal, call).await {
                Ok(()) => {
                    self.shift(context, kept, "sent", "done", None, None, entry())
                        .await?;
                    return Ok(true);
                }
                Err(ActFault::Refused(refused)) => {
                    let code = refused.failure.code().to_string();
                    let told = entry().refused(&code);
                    let moved = self
                        .shift(
                            context,
                            kept,
                            "sent",
                            "refused",
                            None,
                            Some(code.clone()),
                            told,
                        )
                        .await?;
                    if !moved {
                        self.log(context, entry().refused(&code)).await?;
                    }
                    return Err(Fault::Passed(Box::new(refused)));
                }
                Err(ActFault::Lost) => {}
            }
        }
        self.later(principal, Pending::Action(kept.id));
        Ok(false)
    }

    /// Asks the owner once more about an action that got no answer, under the same key and
    /// pass. `true` when nothing is left to do.
    pub(crate) async fn ask_again(
        &self,
        context: &mut Context,
        principal: &Principal,
        id: RowId,
    ) -> Result<bool, Fault> {
        let kept = self.by_id(context, &uuid(*id.as_bytes())?).await?;
        if kept.state != "sent" {
            return Ok(true);
        }
        let call = ActionCall {
            action: kept.spec.0,
            class: kept.spec.3,
            subject: &kept.subject,
            party: kept.party,
            change: kept.change.as_deref(),
            content: None,
            key: &kept.key,
            reason: &kept.reason,
        };
        match self.peers.act(principal, call).await {
            Ok(()) => {
                let entry = self
                    .entry(principal, APPROVE, None)
                    .party(kept.party)
                    .subject(&kept.subject)
                    .reason(&kept.reason);
                self.shift(context, &kept, "sent", "done", None, None, entry)
                    .await?;
                Ok(true)
            }
            // A refusal of a later try does not say what became of the first one.
            Err(ActFault::Refused(_)) => {
                self.peers.raise("ops.actionUnanswered", &kept.key);
                Ok(true)
            }
            Err(ActFault::Lost) => Ok(false),
        }
    }

    pub(crate) async fn approve(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::ApproveAction>,
        request: ApproveActionRequest,
    ) -> Result<ApproveActionResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let once = Once::of(&*self.peers, admitted, &request)?;
        once.check(context, APPROVE).await?;
        let role = self.role(principal, person).await?;
        let kept = self.by_id(context, &request.action_id).await?;
        let entry = self
            .entry(principal, APPROVE, Some(&role))
            .reason(request.reason.as_str())
            .party(kept.party)
            .subject(&kept.subject);
        let second = principal
            .evidence()
            .signed()
            .and_then(kit_contract::Signed::second);
        let maker = kept.preparer == person.to_string();
        if maker || second == Some(person) {
            self.log(context, entry.refused("WLT-2511")).await?;
            return Err(Fault::Own(OpsError::OwnDecision));
        }
        if !kept.spec.2.contains(&role.as_str()) || kept.spec.3 < 2 {
            self.log(context, entry.refused("WLT-0005")).await?;
            return Err(not_allowed());
        }
        if kept.change != Some(request.change_id.to_string()) {
            return Err(Fault::Own(OpsError::ProposalStale));
        }
        self.still_open(context, principal, person, kept.party, kept.spec.3, &entry)
            .await?;
        self.mark(context, APPROVE, once).await?;
        self.unchanged(context, principal, &kept).await?;
        let done = self
            .execute(context, principal, &kept, Some(person), None, APPROVE)
            .await?;
        Ok(ApproveActionResponse {
            action_id: request.action_id,
            done,
        })
    }

    pub(crate) async fn reject(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::RejectAction>,
        request: RejectActionRequest,
    ) -> Result<RejectActionResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let once = Once::of(&*self.peers, admitted, &request)?;
        once.check(context, REJECT).await?;
        let role = self.role(principal, person).await?;
        let kept = self.by_id(context, &request.action_id).await?;
        if !kept.spec.2.contains(&role.as_str()) {
            return Err(not_allowed());
        }
        let entry = self
            .entry(principal, REJECT, Some(&role))
            .reason(request.reason.as_str())
            .party(kept.party)
            .subject(&kept.subject);
        self.mark(context, REJECT, once).await?;
        let moved = self
            .shift(context, &kept, "prepared", "rejected", None, None, entry)
            .await?;
        // Another call may have rejected it between the read and the write.
        if !moved && self.by_id(context, &request.action_id).await?.state != "rejected" {
            return Err(Fault::Own(OpsError::ProposalStale));
        }
        if let Some(change) = &kept.change {
            self.peers.end_change(principal, change).await?;
        }
        Ok(RejectActionResponse {
            action_id: request.action_id,
        })
    }
}
