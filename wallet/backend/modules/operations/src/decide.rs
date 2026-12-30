// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Decisions on items, their second person, deadlines and statistics (`OPS-046`,
//! `OPS-050`, `OPS-051`).

use kit_contract::{Admitted, Code, EntityRef, Principal, Refusal, Wire};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::StaffId;

use crate::entry::{Entry, restriction};
use crate::fault::{DAMAGED, Fault, refusal};
use crate::module::OpsModule;
use crate::once::Once;
use crate::peers::StaffAct;
use crate::peers::{ActFault, DecisionCall, Peers};
use crate::queries::{
    AddDecided, DecidedBefore, EscalateDue, FinishItem, FreeIdle, Proposal, Propose, QueueStats,
    ReturnToQueue, TellOverdue,
};
use crate::view::staff_of;
use crate::work::Held;
use crate::{
    ApproveDecisionRequest, ApproveDecisionResponse, DecideItemRequest, DecideItemResponse,
    GetQueueStatsRequest, GetQueueStatsResponse, OpsError, OpsEvent, OpsItem, OpsItemDecided,
    OpsItemOverdue, OpsStat, ReturnItemRequest, ReturnItemResponse, op,
};

/// The bounds of `ops.escalateBefore`.
const BEFORE: (u32, u32) = (900, 432_000);
const DECIDE: &str = "ops.DecideItem";
const APPROVE: &str = "ops.ApproveDecision";

fn stale() -> Fault {
    Fault::General(GeneralError::ChangedMeanwhile)
}

fn same_version(item: &Held, etag: &Code) -> Result<(), Fault> {
    if item.etag.to_string() == etag.as_str() {
        Ok(())
    } else {
        Err(stale())
    }
}

/// What is left to do after the first transaction.
enum Next<A> {
    /// Answered already.
    Done(A),
    /// The owner is to be asked, about the item as it now is.
    Ask(Box<Held>, Option<String>),
}

/// The decision that one call of the owner carries out.
#[derive(Clone)]
struct Carried {
    item: Held,
    from: &'static str,
    decision: String,
    reason: String,
    person: StaffId,
    once: Once,
}

impl<P: Peers> OpsModule<P> {
    pub(crate) async fn not_decided_before(
        &self,
        tx: &mut Tx<'_>,
        person: StaffId,
        subject: &str,
    ) -> Result<(), Fault> {
        let staff = person.to_string();
        match tx.optional::<DecidedBefore>((subject, &staff)).await? {
            Some(_) => Err(Fault::Own(OpsError::OwnDecision)),
            None => Ok(()),
        }
    }

    /// Closes the item as the owner has accepted it, with event and entry.
    async fn finish(
        &self,
        tx: &mut Tx<'_>,
        principal: &Principal,
        operation: &'static str,
        carried: &Carried,
    ) -> Result<OpsItem, Fault> {
        let item = &carried.item;
        let staff = carried.person.to_string();
        let values = (
            item.id.as_str(),
            carried.decision.as_str(),
            staff.as_str(),
            carried.from,
            item.etag,
        );
        if tx.run::<FinishItem>(values).await? != 1 {
            return Err(stale());
        }
        tx.run::<AddDecided>((&item.subject, &staff)).await?;
        let code = |text: &str| Code::parse(text).map_err(|_| DAMAGED);
        let event = OpsItemDecided {
            item_id: code(&item.id)?,
            kind: code(&item.kind)?,
            subject_id: EntityRef::parse(&item.subject).map_err(|_| DAMAGED)?,
            decision_code: code(&carried.decision)?,
        };
        kit_events::write(tx, &item.subject, &OpsEvent::ItemDecided(event)).await?;
        let entry = self.entry(principal, operation, None);
        item.about(entry).reason(&carried.reason).write(tx).await?;
        self.item_now(tx, &item.id).await
    }

    /// Asks the owner. `false` where no answer came: the item stays as it is and nothing
    /// is shown as settled.
    async fn ask_owner(
        &self,
        context: &mut Context,
        principal: &Principal,
        carried: &Carried,
        change: Option<&str>,
        key: &str,
    ) -> Result<bool, Fault> {
        let act = StaffAct {
            action: DECIDE,
            subject: &carried.item.subject,
            key,
        };
        self.cleared(context, principal, act, DECIDE).await?;
        let call = DecisionCall {
            kind: &carried.item.kind,
            subject: &carried.item.subject,
            decision: &carried.decision,
            change,
            key,
            reason: &carried.reason,
        };
        match self.peers.decide(principal, call).await {
            Ok(()) => Ok(true),
            Err(ActFault::Lost) => Ok(false),
            Err(ActFault::Refused(refused)) => {
                let code = refused.failure.code().to_string();
                let entry = self.entry(principal, DECIDE, None).refused(&code);
                let entry: Entry = carried.item.about(entry);
                self.log(context, entry).await?;
                Err(Fault::Passed(Box::new(refused)))
            }
        }
    }

    pub(crate) async fn decide(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::DecideItem>,
        request: DecideItemRequest,
    ) -> Result<DecideItemResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let once = Once::of(&*self.peers, admitted, &request)?;
        once.check(&self.boundaries, context, DECIDE).await?;
        let second = self.peers.needs_second(
            self.kind_of(context, &request.item_id).await?.as_str(),
            &request.decision,
        );
        let boundary = Boundary::new("ops.Decide", "store2", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let next = context
            .transaction_boxed(Cause::operation(DECIDE), |tx| {
                let (once, request) = (once.clone(), request.clone());
                Box::pin(async move {
                    if let Some(first) = once.answer(tx).await? {
                        return Ok(Next::Done(first));
                    }
                    let item = self.item_row(tx, request.item_id.as_str()).await?;
                    self.may_work(tx, principal, person, &item).await?;
                    if !item.held_by(person) {
                        return Err(Fault::General(GeneralError::NotAllowed));
                    }
                    // A repeat of a call that got no answer asks again, although the
                    // first one has moved the version on.
                    let begun = once.begun("DecideItem.begun");
                    if !second && begun.mark_only(tx).await? {
                        return Ok(Next::Ask(Box::new(item), None));
                    }
                    same_version(&item, &request.etag)?;
                    self.not_decided_before(tx, person, &item.subject).await?;
                    if !second {
                        // Activity: the claim cannot run out while the owner is asked.
                        let holder = item.holder.as_deref();
                        self.set_item(tx, &item, "claimed", holder, None).await?;
                        let item = self.item_row(tx, &item.id).await?;
                        return Ok(Next::Ask(Box::new(item), None));
                    }
                    let field = GeneralError::InvalidRequest { field: "change_id" };
                    let change = request.change_id.ok_or(Fault::General(field))?.to_string();
                    let staff = person.to_string();
                    let values = (
                        item.id.as_str(),
                        request.decision.as_str(),
                        staff.as_str(),
                        change.as_str(),
                        item.etag,
                    );
                    if tx.run::<Propose>(values).await? != 1 {
                        return Err(stale());
                    }
                    let entry = self.entry(principal, DECIDE, None);
                    item.about(entry)
                        .reason(request.reason.as_str())
                        .write(tx)
                        .await?;
                    let answer = DecideItemResponse {
                        item: self.item_now(tx, &item.id).await?,
                    };
                    once.keep(tx, Some(&answer.write().to_string())).await?;
                    Ok::<_, Fault>(Next::Done(answer))
                })
            })
            .await?;
        let item = match next {
            Next::Done(answer) => return Ok(answer),
            Next::Ask(item, _) => *item,
        };
        let carried = Carried {
            item,
            from: "claimed",
            decision: request.decision.as_str().to_owned(),
            reason: request.reason.as_str().to_owned(),
            person,
            once,
        };
        let key = admitted.key().map(ToString::to_string).ok_or(DAMAGED)?;
        if !self
            .ask_owner(context, principal, &carried, None, &key)
            .await?
        {
            let item = crate::queue::read(&*self.peers, context, &carried.item.id).await?;
            return Ok(DecideItemResponse { item });
        }
        let boundary = Boundary::new("ops.Decide", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        context
            .transaction_boxed(Cause::operation(DECIDE), |tx| {
                let carried = carried.clone();
                Box::pin(async move {
                    if let Some(first) = carried.once.answer(tx).await? {
                        return Ok(first);
                    }
                    let item = self.finish(tx, principal, DECIDE, &carried).await?;
                    let answer = DecideItemResponse { item };
                    let written = answer.write().to_string();
                    carried.once.keep(tx, Some(&written)).await?;
                    Ok::<_, Fault>(answer)
                })
            })
            .await
    }

    async fn kind_of(&self, context: &mut Context, id: &Code) -> Result<String, Fault> {
        let item = crate::queue::read(&*self.peers, context, id.as_str()).await?;
        Ok(item.kind.as_str().to_owned())
    }

    pub(crate) async fn approve_proposal(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::ApproveDecision>,
        request: ApproveDecisionRequest,
    ) -> Result<ApproveDecisionResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let once = Once::of(&*self.peers, admitted, &request)?;
        let boundary = Boundary::new("ops.ApproveProposal", "store2", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let next = context
            .transaction_boxed(Cause::operation(APPROVE), |tx| {
                let (once, request) = (once.clone(), request.clone());
                Box::pin(async move {
                    if let Some(first) = once.answer(tx).await? {
                        return Ok(Next::Done(first));
                    }
                    let item = self.item_row(tx, request.item_id.as_str()).await?;
                    self.may_work(tx, principal, person, &item).await?;
                    let found = tx.optional::<Proposal>((&item.id,)).await?;
                    let (decision, maker, change) = found.ok_or(DAMAGED)?;
                    if maker == Some(person.to_string()) {
                        return Err(Fault::Own(OpsError::OwnDecision));
                    }
                    if item.state != "proposed" || change != Some(request.change_id.to_string()) {
                        return Err(Fault::Own(OpsError::ProposalStale));
                    }
                    same_version(&item, &request.etag)?;
                    self.not_decided_before(tx, person, &item.subject).await?;
                    Ok::<_, Fault>(Next::Ask(Box::new(item), decision))
                })
            })
            .await?;
        let (item, decision) = match next {
            Next::Done(answer) => return Ok(answer),
            Next::Ask(item, decision) => (*item, decision.ok_or(DAMAGED)?),
        };
        let carried = Carried {
            item,
            from: "proposed",
            decision,
            reason: request.reason.as_str().to_owned(),
            person,
            once,
        };
        // Whoever approves, the owner sees one key for one change.
        let change = request.change_id.to_string();
        if !self
            .ask_owner(context, principal, &carried, Some(&change), &change)
            .await?
        {
            let item = crate::queue::read(&*self.peers, context, &carried.item.id).await?;
            return Ok(ApproveDecisionResponse { item });
        }
        let boundary = Boundary::new("ops.ApproveProposal", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        context
            .transaction_boxed(Cause::operation(APPROVE), |tx| {
                let carried = carried.clone();
                Box::pin(async move {
                    if let Some(first) = carried.once.answer(tx).await? {
                        return Ok(first);
                    }
                    let item = self.finish(tx, principal, APPROVE, &carried).await?;
                    let answer = ApproveDecisionResponse { item };
                    let written = answer.write().to_string();
                    carried.once.keep(tx, Some(&written)).await?;
                    Ok::<_, Fault>(answer)
                })
            })
            .await
    }

    pub(crate) async fn give_back(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ReturnItem>,
        request: ReturnItemRequest,
    ) -> Result<ReturnItemResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let item = self.item_row(tx, request.item_id.as_str()).await?;
        self.may_work(tx, principal, person, &item).await?;
        same_version(&item, &request.etag)?;
        let found = tx.optional::<Proposal>((&item.id,)).await?;
        if found.and_then(|(_, maker, _)| maker) == Some(person.to_string()) {
            return Err(Fault::Own(OpsError::OwnDecision));
        }
        if tx.run::<ReturnToQueue>((&item.id, item.etag)).await? != 1 {
            return Err(Fault::Own(OpsError::ProposalStale));
        }
        let entry = self.entry(principal, "ops.ReturnItem", None);
        item.about(entry)
            .reason(request.reason.as_str())
            .write(tx)
            .await?;
        let answer = ReturnItemResponse {
            item: self.item_now(tx, &item.id).await?,
        };
        once.keep(tx, Some(&answer.write().to_string())).await?;
        Ok(answer)
    }

    /// The timer of the queues: idle claims end, items near their deadline are escalated
    /// once, and each red item is told once.
    ///
    /// # Errors
    ///
    /// The database did not answer; nothing was changed.
    pub async fn sweep(&self, context: &mut Context) -> Result<(), Refusal<OpsError>> {
        let idle = self.idle_seconds();
        let before = self.peers.escalate_before_seconds();
        let before = i64::from(before.clamp(BEFORE.0, BEFORE.1));
        let boundary = Boundary::new("ops.Sweep", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        context
            .transaction_boxed(Cause::job("ops.SweepQueues"), |tx| {
                Box::pin(async move {
                    tx.run::<FreeIdle>((idle,)).await?;
                    for (id, kind, subject) in tx.take::<EscalateDue>((before,)).await? {
                        let system = Entry::of_system(self, "ops.EscalateItem", &id);
                        system
                            .subject(&subject)
                            .restricted(restriction(&kind, ""))
                            .write(tx)
                            .await?;
                    }
                    for (id, kind, subject) in tx.take::<TellOverdue>(()).await? {
                        let code = |text: &str| Code::parse(text).map_err(|_| DAMAGED);
                        let event = OpsItemOverdue {
                            item_id: code(&id)?,
                            kind: code(&kind)?,
                            subject_id: EntityRef::parse(&subject).map_err(|_| DAMAGED)?,
                        };
                        kit_events::write(tx, &subject, &OpsEvent::ItemOverdue(event)).await?;
                    }
                    Ok::<_, Fault>(())
                })
            })
            .await
            .map_err(refusal)
    }

    /// Numbers by queue; nothing about persons (`OPS-051`).
    pub(crate) async fn stats(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::GetQueueStats>,
        request: GetQueueStatsRequest,
    ) -> Result<GetQueueStatsResponse, Fault> {
        let wanted = request.kind.as_ref().map(Code::as_str);
        let kinds: Vec<String> = self
            .peers
            .queues_of(admitted.principal())
            .await?
            .iter()
            .map(|k| k.code())
            .filter(|k| wanted.is_none_or(|w| w == *k))
            .map(str::to_owned)
            .collect();
        let rows = context
            .read_boxed(|rx| {
                let kinds = kinds.clone();
                Box::pin(async move { Ok::<_, Fault>(rx.all::<QueueStats>((&kinds,)).await?) })
            })
            .await?;
        let number = |n: i64| u64::try_from(n).map_err(|_| DAMAGED);
        let stats = rows
            .into_iter()
            .map(|(kind, open, red, oldest, decided, mean, breaches)| {
                Ok(OpsStat {
                    kind: Code::parse(&kind).map_err(|_| DAMAGED)?,
                    team: None,
                    open: number(open)?,
                    red: number(red)?,
                    oldest_seconds: number(oldest)?,
                    decided: number(decided)?,
                    mean_decision_seconds: number(mean)?,
                    breaches: number(breaches)?,
                })
            })
            .collect::<Result<_, Fault>>()?;
        Ok(GetQueueStatsResponse { stats })
    }
}
