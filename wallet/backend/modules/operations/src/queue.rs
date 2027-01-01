// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The queues: items as their owners put them, and claims (`OPS-040` to `OPS-043`,
//! `OPS-045`, `OPS-046`).

use kit_contract::shared::queue::{
    PutRequest, QueueKind, QueuePriority, WithdrawRequest, op as queue,
};
use kit_contract::{Admitted, Code, EntityRef, Module, Principal, Wire};
use kit_db::{Cause, Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundaries, Boundary, Moment};
use kit_ids::{Instant, PartyId, StaffId};

use crate::access::{Closed, closed};
use crate::entry::{Entry, restriction};
use crate::fault::{DAMAGED, Fault};
use crate::module::OpsModule;
use crate::once::Once;
use crate::peers::Peers;
use crate::queries::{
    ClaimFirst, DecidedBefore, FreeIdle, ItemHolder, ItemOrigin, OpenItems, PutItem, ReadItem,
    WithdrawItem,
};
use crate::{
    ClaimItemResponse, OpsAccessRefused, OpsColour, OpsError, OpsEvent, OpsItem, OpsItemDecided,
    OpsItemState, OpsPriority, TakeNextResponse,
};

/// The bounds of `ops.claimIdleTimeout` and `ops.deadlineAmber`.
const AMBER: (u32, u32) = (10, 60);

/// The module that owns a queue (operations document, section 18).
fn owner(kind: QueueKind) -> Module {
    use QueueKind as K;
    match kind {
        K::IdentityReview => Module::Onboarding,
        K::RecoveryReview => Module::Identity,
        K::HeldMovements | K::AmlAlerts | K::ScreeningHits | K::FraudReports => Module::Risk,
        K::WalletReview => Module::Wallets,
        K::UnknownMovements => Module::Movement,
        K::Reconciliation => Module::Settlement,
        K::Complaints | K::Disputes => Module::Support,
        K::LoanReview | K::Hardship => Module::Lending,
        K::AgentReview => Module::Agents,
        K::MerchantReview => Module::Merchants,
        K::PartnerReview => Module::Marketplace,
        K::PrivacyRequests => Module::Consent,
        K::MigrationExceptions => Module::Migration,
    }
}

pub(crate) fn amber_percent<P: Peers>(peers: &P) -> Result<i32, Fault> {
    let amber = peers.deadline_amber_percent().clamp(AMBER.0, AMBER.1);
    i32::try_from(amber).map_err(|_| DAMAGED)
}

fn caller(pass: &Principal) -> Result<Module, Fault> {
    let module = pass.calling_module();
    module.ok_or(Fault::General(GeneralError::NotAllowed))
}

impl<P: Peers> OpsModule<P> {
    /// Keeps one item for one ID. Only the owner of its queue puts it.
    pub(crate) async fn put_item(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<queue::Put>,
        request: PutRequest,
    ) -> Result<(), Fault> {
        let peers = &*self.peers;
        let item = request.item;
        if caller(admitted.principal())? != owner(item.kind) {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        let priority: i16 = match item.priority {
            QueuePriority::Critical => 0,
            QueuePriority::High => 1,
            QueuePriority::Normal => 2,
            QueuePriority::Low => 3,
        };
        let (id, kind) = (item.id.as_str(), item.kind.code());
        let subject = item.subject_id.as_str();
        let party = item.party_id.map(|p| p.to_string());
        let deadline = item.deadline_at.map(Instant::unix_millis);
        let after = i64::from(peers.queue_deadline_seconds(item.kind));
        let reason = item.reason_code.as_str();
        let row = (
            id,
            kind,
            subject,
            party.as_deref(),
            priority,
            reason,
            deadline,
            after,
        );
        if tx.run::<PutItem>(row).await? == 0 {
            // A repeat changes nothing; another item under the same ID is refused.
            let kept = tx.optional::<ItemOrigin>((id,)).await?.ok_or(DAMAGED)?;
            if (kept.0.as_str(), kept.1.as_str(), kept.2) != (kind, subject, party) {
                return Err(Fault::General(GeneralError::InvalidRequest {
                    field: "item.id",
                }));
            }
            return Ok(());
        }
        self.entry(admitted.principal(), "ops.PutItem", None)
            .subject(subject)
            .party(item.party_id)
            .reason(reason)
            .restricted(restriction(kind, reason))
            .write(tx)
            .await
    }

    /// Ends an item whose subject its owner has settled.
    pub(crate) async fn withdraw_item(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<queue::Withdraw>,
        request: WithdrawRequest,
    ) -> Result<(), Fault> {
        let module = caller(admitted.principal())?;
        let kinds: Vec<String> = QueueKind::ALL
            .iter()
            .filter(|kind| owner(**kind) == module)
            .map(|kind| kind.code().to_owned())
            .collect();
        let id = request.id.as_str();
        let Some((kind, subject, party, reason)) =
            tx.optional::<WithdrawItem>((id, &kinds)).await?
        else {
            return Ok(());
        };
        let party = party
            .map(|p| PartyId::parse(&p).map_err(|_| DAMAGED))
            .transpose()?;
        self.entry(admitted.principal(), "ops.WithdrawItem", None)
            .subject(&subject)
            .party(party)
            .restricted(restriction(&kind, &reason))
            .write(tx)
            .await?;
        let event = OpsItemDecided {
            item_id: request.id.clone(),
            kind: Code::parse(&kind).map_err(|_| DAMAGED)?,
            subject_id: EntityRef::parse(&subject).map_err(|_| DAMAGED)?,
            decision_code: Code::parse("withdrawn").map_err(|_| DAMAGED)?,
        };
        kit_events::write(tx, &subject, &OpsEvent::ItemDecided(event)).await?;
        Ok(())
    }
}

fn state(word: &str) -> Result<OpsItemState, Fault> {
    Ok(match word {
        "new" => OpsItemState::New,
        "claimed" => OpsItemState::Claimed,
        "waiting" => OpsItemState::Waiting,
        "proposed" => OpsItemState::Proposed,
        "decided" => OpsItemState::Decided,
        "returned" => OpsItemState::Returned,
        "escalated" => OpsItemState::Escalated,
        _ => return Err(DAMAGED),
    })
}

pub(crate) async fn read<P: Peers>(
    peers: &P,
    context: &mut Context,
    id: &str,
) -> Result<OpsItem, Fault> {
    let amber = amber_percent(peers)?;
    let owned = id.to_owned();
    let row = context
        .read_boxed(|rx| {
            let id = owned.clone();
            Box::pin(async move { Ok::<_, Fault>(rx.optional::<ReadItem>((&id, amber)).await?) })
        })
        .await?;
    let row = row.ok_or(Fault::General(GeneralError::NotFound))?;
    item_of(id, row)
}

pub(crate) type ItemColumns = (
    String,
    String,
    Option<String>,
    i16,
    String,
    i64,
    String,
    Option<String>,
    Option<i64>,
    String,
    i64,
    Option<String>,
);

/// The item as the interface shows it.
pub(crate) fn item_of(id: &str, row: ItemColumns) -> Result<OpsItem, Fault> {
    let (kind, subject, party, priority, reason, deadline, word, by, at, colour, etag, proposal) =
        row;
    let instant = |millis| Instant::from_unix_millis(millis).map_err(|_| DAMAGED);
    Ok(OpsItem {
        item_id: Code::parse(id).map_err(|_| DAMAGED)?,
        kind: Code::parse(&kind).map_err(|_| DAMAGED)?,
        subject_id: EntityRef::parse(&subject).map_err(|_| DAMAGED)?,
        party_id: party
            .map(|p| PartyId::parse(&p).map_err(|_| DAMAGED))
            .transpose()?,
        priority: match priority {
            0 => OpsPriority::Critical,
            1 => OpsPriority::High,
            2 => OpsPriority::Normal,
            _ => OpsPriority::Low,
        },
        deadline_at: instant(deadline)?,
        reason_code: Code::parse(&reason).map_err(|_| DAMAGED)?,
        state: state(&word)?,
        colour: match colour.as_str() {
            "green" => OpsColour::Green,
            "amber" => OpsColour::Amber,
            _ => OpsColour::Red,
        },
        claimed_by: by
            .map(|s| StaffId::parse(&s).map_err(|_| DAMAGED))
            .transpose()?,
        claimed_at: at.map(instant).transpose()?,
        proposed_decision: proposal
            .map(|p| Code::parse(&p).map_err(|_| DAMAGED))
            .transpose()?,
        etag: Code::parse(&etag.to_string()).map_err(|_| DAMAGED)?,
    })
}

/// Returns idle claims to `new`, then gives the first of the items that is still open to
/// the person. Two persons never get the same one: one statement locks and claims it.
async fn take_in(
    tx: &mut Tx<'_>,
    idle: i64,
    staff: &str,
    ids: &[String],
    entry: Entry,
) -> Result<Option<String>, Fault> {
    tx.run::<FreeIdle>((idle,)).await?;
    let taken = tx
        .take::<ClaimFirst>((ids, staff))
        .await?
        .into_iter()
        .next();
    if let Some((_, kind, subject, party, reason)) = &taken {
        let party = party
            .as_deref()
            .map(|p| PartyId::parse(p).map_err(|_| DAMAGED))
            .transpose()?;
        let restricted = restriction(kind, reason);
        let entry = entry.subject(subject).party(party).restricted(restricted);
        entry.write(tx).await?;
    }
    Ok(taken.map(|(id, ..)| id))
}

/// Records a claim that was refused, and tells of it where the item concerns a customer.
async fn refused(
    boundaries: &Boundaries,
    context: &mut Context,
    entry: Entry,
    person: StaffId,
    party: Option<PartyId>,
    code: &'static str,
) -> Result<(), Fault> {
    let entry = entry.party(party).refused(code);
    let error_code = Code::parse(code).map_err(|_| DAMAGED)?;
    let boundary = Boundary::new("ops.Refused", "store", Moment::BeforeChange);
    boundaries.step_boundary(boundary);
    context
        .transaction_boxed(Cause::operation("ops.ClaimItem"), |tx| {
            let (entry, error_code) = (entry.clone(), error_code.clone());
            Box::pin(async move {
                if let Some(party_id) = party {
                    let event = OpsAccessRefused {
                        staff_id: person,
                        party_id,
                        error_code,
                    };
                    kit_events::write(tx, party_id, &OpsEvent::AccessRefused(event)).await?;
                }
                entry.write(tx).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
}

impl<P: Peers> OpsModule<P> {
    pub(crate) async fn claim(
        &self,
        context: &mut Context,
        pass: &Principal,
        item: &Code,
        once: Once,
    ) -> Result<ClaimItemResponse, Fault> {
        once.check(&self.boundaries, context, "ops.ClaimItem")
            .await?;
        let peers = &*self.peers;
        let person = pass
            .staff_id()
            .ok_or(Fault::General(GeneralError::NotAllowed))?;
        let id = item.as_str().to_owned();
        let found = context
            .read_boxed(|rx| {
                let id = id.clone();
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<ItemOrigin>((&id,)).await?) })
            })
            .await?;
        let (kind, subject, party) = found.ok_or(Fault::General(GeneralError::NotFound))?;
        if !peers
            .queues_of(pass)
            .await?
            .iter()
            .any(|k| k.code() == kind)
        {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        let party = party
            .map(|p| PartyId::parse(&p).map_err(|_| DAMAGED))
            .transpose()?;
        let role = peers.role_of(pass, person, &[]).await?;
        let entry = self
            .entry(pass, "ops.ClaimItem", role.as_ref())
            .subject(&subject)
            .restricted(restriction(&kind, ""));
        if let Some(party) = party {
            let why = closed(peers, context, pass, person, &[party]).await?;
            if let Some((_, why)) = why.first() {
                let (code, error) = match why {
                    Closed::Own => ("WLT-2511", OpsError::OwnDecision),
                    Closed::Protected => ("WLT-2508", OpsError::ProtectedRecord),
                };
                refused(&self.boundaries, context, entry, person, Some(party), code).await?;
                peers.alert(person, code).await;
                return Err(Fault::Own(error));
            }
        }
        let (of, staff) = (subject.clone(), person.to_string());
        let before = context
            .read_boxed(|rx| {
                let (of, staff) = (of.clone(), staff.clone());
                Box::pin(async move {
                    Ok::<_, Fault>(rx.optional::<DecidedBefore>((&of, &staff)).await?)
                })
            })
            .await?;
        if before.is_some() {
            refused(&self.boundaries, context, entry, person, party, "WLT-2511").await?;
            return Err(Fault::Own(OpsError::OwnDecision));
        }
        let taking = entry.clone().party(None);
        let idle = self.idle_seconds();
        let (ids, staff) = (vec![id.clone()], person.to_string());
        let boundary = Boundary::new("ops.Claim", "store2", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let taken = context
            .transaction_boxed(Cause::operation("ops.ClaimItem"), |tx| {
                let (ids, staff, taking) = (ids.clone(), staff.clone(), taking.clone());
                let once = once.clone();
                Box::pin(async move {
                    // Two calls under one key claim one after the other.
                    once.mark_only(tx).await?;
                    take_in(tx, idle, &staff, &ids, taking).await
                })
            })
            .await?;
        if taken.is_none() {
            // Held already by this person is a repeat; anything else is held or settled.
            let boundary = Boundary::new("ops.Claim", "store", Moment::BeforeChange);
            self.boundaries.step_boundary(boundary);
            let now = context
                .transaction_boxed(Cause::operation("ops.ClaimItem"), |tx| {
                    let id = id.clone();
                    Box::pin(
                        async move { Ok::<_, Fault>(tx.optional::<ItemHolder>((&id,)).await?) },
                    )
                })
                .await?;
            let holder = now.and_then(|(_, by)| by);
            if holder != Some(person.to_string()) {
                refused(&self.boundaries, context, entry, person, party, "WLT-2510").await?;
                let role = match holder.and_then(|h| StaffId::parse(&h).ok()) {
                    Some(holder) => peers.role_of(pass, holder, &[]).await?,
                    None => None,
                };
                let role = match role {
                    Some(role) => role,
                    None => Code::parse("unknown").map_err(|_| DAMAGED)?,
                };
                return Err(Fault::Own(OpsError::ItemClaimed { role }));
            }
        }
        let item = read(peers, context, &id).await?;
        Ok(ClaimItemResponse { item })
    }

    pub(crate) async fn next_item(
        &self,
        context: &mut Context,
        pass: &Principal,
        kind: Option<&Code>,
        once: Once,
    ) -> Result<TakeNextResponse, Fault> {
        let peers = &*self.peers;
        let person = pass
            .staff_id()
            .ok_or(Fault::General(GeneralError::NotAllowed))?;
        let kinds: Vec<String> = peers
            .queues_of(pass)
            .await?
            .iter()
            .map(|k| k.code())
            .filter(|k| kind.is_none_or(|wanted| wanted.as_str() == *k))
            .map(str::to_owned)
            .collect();
        let open = context
            .read_boxed(|rx| {
                let kinds = kinds.clone();
                Box::pin(async move { Ok::<_, Fault>(rx.all::<OpenItems>((&kinds,)).await?) })
            })
            .await?;
        let mut parties = Vec::new();
        for (_, party) in &open {
            if let Some(party) = party {
                parties.push(PartyId::parse(party).map_err(|_| DAMAGED)?);
            }
        }
        let shut = closed(peers, context, pass, person, &parties).await?;
        let ids: Vec<String> = open
            .into_iter()
            .filter(|(_, party)| {
                let party = party.as_deref();
                !shut
                    .iter()
                    .any(|(s, _)| party == Some(s.to_string().as_str()))
            })
            .map(|(id, _)| id)
            .collect();
        let role = peers.role_of(pass, person, &[]).await?;
        let entry = self.entry(pass, "ops.TakeNext", role.as_ref());
        let (idle, staff) = (self.idle_seconds(), person.to_string());
        // The answer is kept with the claim, so a repeat takes no second item.
        let boundary = Boundary::new("ops.NextItem", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        context
            .transaction_boxed(Cause::operation("ops.TakeNext"), |tx| {
                let (once, ids) = (once.clone(), ids.clone());
                let (staff, entry) = (staff.clone(), entry.clone());
                Box::pin(async move {
                    if let Some(first) = once.answer(tx).await? {
                        return Ok(first);
                    }
                    let item = match take_in(tx, idle, &staff, &ids, entry).await? {
                        Some(id) => Some(self.item_now(tx, &id).await?),
                        None => None,
                    };
                    let answer = TakeNextResponse { item };
                    once.keep(tx, Some(&answer.write().to_string())).await?;
                    Ok::<_, Fault>(answer)
                })
            })
            .await
    }
}
