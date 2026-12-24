// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Work on items: lists, release, hand-over, escalation, comments and links (`OPS-043`,
//! `OPS-044`, `OPS-046`).
//!
//! The changes here ask the other parts inside their transaction only for what the module
//! holds itself: the signed lists and the marks of protected records.

use kit_contract::{Admitted, Code, Declared, Principal, Token, Wire};
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_ids::{PartyId, PrivateTextId, StaffId};

use crate::access::closed;
use crate::entry::{Entry, restriction};
use crate::fault::{DAMAGED, Fault};
use crate::module::OpsModule;
use crate::once::Once;
use crate::peers::Peers;
use crate::queries::{
    AddComment, AddLink, Comments, ItemRow, Links, ListItems, OwnParties, ReadItem, SetItem,
};
use crate::queue::{amber_percent, item_of};
use crate::view::staff_of;
use crate::{
    CommentItemRequest, CommentItemResponse, EscalateItemRequest, EscalateItemResponse,
    GetItemRequest, GetItemResponse, HandOverItemRequest, HandOverItemResponse, LinkItemsRequest,
    LinkItemsResponse, ListQueueRequest, ListQueueResponse, OpsError, OpsItem, OpsItemState,
    ReleaseItemRequest, ReleaseItemResponse, op,
};

/// The bounds of `ops.claimIdleTimeout`.
const IDLE: (u32, u32) = (300, 14_400);
const PAGE: usize = 50;

fn not_allowed() -> Fault {
    Fault::General(GeneralError::NotAllowed)
}

fn state_word(state: OpsItemState) -> &'static str {
    match state {
        OpsItemState::New => "new",
        OpsItemState::Claimed => "claimed",
        OpsItemState::Waiting => "waiting",
        OpsItemState::Proposed => "proposed",
        OpsItemState::Decided => "decided",
        OpsItemState::Returned => "returned",
        OpsItemState::Escalated => "escalated",
    }
}

/// What a change needs to know of an item.
#[derive(Clone)]
pub(crate) struct Held {
    pub(crate) id: String,
    pub(crate) kind: String,
    pub(crate) subject: String,
    pub(crate) party: Option<PartyId>,
    pub(crate) reason: String,
    pub(crate) state: String,
    pub(crate) holder: Option<String>,
    pub(crate) etag: i64,
    live: bool,
}

impl Held {
    /// Whether the person holds it with a claim that has not run out.
    pub(crate) fn held_by(&self, person: StaffId) -> bool {
        self.live && self.state == "claimed" && self.holder == Some(person.to_string())
    }

    pub(crate) fn about(&self, entry: Entry) -> Entry {
        entry
            .subject(&self.subject)
            .party(self.party)
            .restricted(restriction(&self.kind, &self.reason))
    }
}

impl<P: Peers> OpsModule<P> {
    pub(crate) fn idle_seconds(&self) -> i64 {
        i64::from(self.peers.claim_idle_seconds().clamp(IDLE.0, IDLE.1))
    }

    pub(crate) async fn item_row(&self, tx: &mut Tx<'_>, id: &str) -> Result<Held, Fault> {
        let row = tx.optional::<ItemRow>((id, self.idle_seconds())).await?;
        let (kind, subject, party, reason, state, holder, etag, live) =
            row.ok_or(Fault::General(GeneralError::NotFound))?;
        let party = party
            .map(|p| PartyId::parse(&p).map_err(|_| DAMAGED))
            .transpose()?;
        Ok(Held {
            id: id.to_owned(),
            kind,
            subject,
            party,
            reason,
            state,
            holder,
            etag,
            live,
        })
    }

    /// The checks of a claim for the person of the pass, inside a transaction.
    pub(crate) async fn may_work(
        &self,
        tx: &mut Tx<'_>,
        principal: &Principal,
        person: StaffId,
        item: &Held,
    ) -> Result<(), Fault> {
        let queues = self.peers.queues_of(principal).await?;
        if !queues.iter().any(|k| k.code() == item.kind) {
            return Err(not_allowed());
        }
        let protected_right = principal
            .evidence()
            .signed()
            .is_some_and(|s| s.holds("wallet.ops.view.protected"));
        self.record_open(tx, principal, person, item.party, protected_right)
            .await
    }

    /// Refuses an item about a record closed to the person (`OPS-046`).
    async fn record_open(
        &self,
        tx: &mut Tx<'_>,
        principal: &Principal,
        person: StaffId,
        party: Option<PartyId>,
        protected_right: bool,
    ) -> Result<(), Fault> {
        let Some(party) = party else {
            return Ok(());
        };
        let unit = self.peers.unit_of(principal, person).await?;
        let unit = unit.ok_or_else(not_allowed)?;
        let (ids, staff) = (vec![party.to_string()], person.to_string());
        let own = tx.all::<OwnParties>((&ids, &staff, unit.as_str())).await?;
        if !own.is_empty() {
            return Err(Fault::Own(OpsError::OwnDecision));
        }
        if !protected_right && !self.peers.protected(principal, &[party]).await?.is_empty() {
            return Err(Fault::Own(OpsError::ProtectedRecord));
        }
        Ok(())
    }

    pub(crate) async fn item_now(&self, tx: &mut Tx<'_>, id: &str) -> Result<OpsItem, Fault> {
        let amber = amber_percent(&*self.peers)?;
        let row = tx.optional::<ReadItem>((id, amber)).await?.ok_or(DAMAGED)?;
        item_of(id, row)
    }

    /// Moves the item as it was read; a change in between is refused.
    pub(crate) async fn set_item(
        &self,
        tx: &mut Tx<'_>,
        item: &Held,
        state: &str,
        holder: Option<&str>,
        draft: Option<&str>,
    ) -> Result<(), Fault> {
        let values = (item.id.as_str(), state, holder, draft, item.etag);
        if tx.run::<SetItem>(values).await? != 1 {
            return Err(Fault::General(GeneralError::ChangedMeanwhile));
        }
        Ok(())
    }

    /// The item, for a person who may work on it.
    async fn workable<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        id: &Code,
    ) -> Result<(StaffId, Held), Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let item = self.item_row(tx, id.as_str()).await?;
        self.may_work(tx, principal, person, &item).await?;
        Ok((person, item))
    }

    pub(crate) async fn release(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ReleaseItem>,
        request: ReleaseItemRequest,
    ) -> Result<ReleaseItemResponse, Fault> {
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let (person, item) = self.workable(tx, admitted, &request.item_id).await?;
        if !item.held_by(person) {
            return Err(not_allowed());
        }
        let draft = request.draft.map(|d| d.to_string());
        self.set_item(tx, &item, "new", None, draft.as_deref())
            .await?;
        let entry = self.entry(admitted.principal(), "ops.ReleaseItem", None);
        item.about(entry).write(tx).await?;
        let answer = ReleaseItemResponse {
            item: self.item_now(tx, &item.id).await?,
        };
        once.keep(tx, Some(&answer.write().to_string())).await?;
        Ok(answer)
    }

    /// Only the holder hands over, and only to someone who could claim the item.
    pub(crate) async fn hand_over(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::HandOverItem>,
        request: HandOverItemRequest,
    ) -> Result<HandOverItemResponse, Fault> {
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let principal = admitted.principal();
        let (person, item) = self.workable(tx, admitted, &request.item_id).await?;
        if !item.held_by(person) {
            return Err(not_allowed());
        }
        self.set_item(tx, &item, "new", None, None).await?;
        if let Some(to) = request.to {
            let queues = self.peers.queues_for(principal, to).await?;
            if !queues.iter().any(|k| k.code() == item.kind) {
                return Err(not_allowed());
            }
            // Whether the other holds the right for protected records is not known here.
            self.record_open(tx, principal, to, item.party, false)
                .await?;
            self.not_decided_before(tx, to, &item.subject).await?;
            let freed = self.item_row(tx, &item.id).await?;
            self.set_item(tx, &freed, "claimed", Some(&to.to_string()), None)
                .await?;
        }
        self.add_comment(tx, &item.id, request.note, person).await?;
        let mut entry = item.about(self.entry(principal, "ops.HandOverItem", None));
        if let Some(to) = request.to {
            entry = entry.subject(&to);
        }
        entry.write(tx).await?;
        let answer = HandOverItemResponse {
            item: self.item_now(tx, &item.id).await?,
        };
        once.keep(tx, Some(&answer.write().to_string())).await?;
        Ok(answer)
    }

    pub(crate) async fn escalate(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::EscalateItem>,
        request: EscalateItemRequest,
    ) -> Result<EscalateItemResponse, Fault> {
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let (person, item) = self.workable(tx, admitted, &request.item_id).await?;
        if !(item.held_by(person) || item.state == "new") {
            return Err(not_allowed());
        }
        self.set_item(tx, &item, "escalated", None, None).await?;
        let entry = self.entry(admitted.principal(), "ops.EscalateItem", None);
        item.about(entry)
            .reason(request.reason.as_str())
            .write(tx)
            .await?;
        let answer = EscalateItemResponse {
            item: self.item_now(tx, &item.id).await?,
        };
        once.keep(tx, Some(&answer.write().to_string())).await?;
        Ok(answer)
    }

    async fn add_comment(
        &self,
        tx: &mut Tx<'_>,
        item: &str,
        note: PrivateTextId,
        author: StaffId,
    ) -> Result<(), Fault> {
        let (note, author) = (note.to_string(), author.to_string());
        tx.run::<AddComment>((item, &note, &author)).await?;
        Ok(())
    }

    pub(crate) async fn comment(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CommentItem>,
        request: CommentItemRequest,
    ) -> Result<CommentItemResponse, Fault> {
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        let (person, item) = self.workable(tx, admitted, &request.item_id).await?;
        self.add_comment(tx, &item.id, request.comment, person)
            .await?;
        // A comment of the holder is activity on the claim.
        if item.held_by(person) {
            self.set_item(tx, &item, "claimed", item.holder.as_deref(), None)
                .await?;
        }
        let entry = self.entry(admitted.principal(), "ops.CommentItem", None);
        item.about(entry).write(tx).await?;
        let answer = CommentItemResponse {
            item: self.item_now(tx, &item.id).await?,
        };
        once.keep(tx, Some(&answer.write().to_string())).await?;
        Ok(answer)
    }

    pub(crate) async fn link(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::LinkItems>,
        request: LinkItemsRequest,
    ) -> Result<LinkItemsResponse, Fault> {
        let once = Once::of(&*self.peers, admitted, &request)?;
        if let Some(first) = once.answer(tx).await? {
            return Ok(first);
        }
        if request.item_id == request.other_id {
            let field = GeneralError::InvalidRequest { field: "other_id" };
            return Err(Fault::General(field));
        }
        let (_, item) = self.workable(tx, admitted, &request.item_id).await?;
        self.workable(tx, admitted, &request.other_id).await?;
        tx.run::<AddLink>((&item.id, request.other_id.as_str()))
            .await?;
        let entry = self.entry(admitted.principal(), "ops.LinkItems", None);
        item.about(entry).write(tx).await?;
        let answer = LinkItemsResponse {
            item: self.item_now(tx, &item.id).await?,
        };
        once.keep(tx, Some(&answer.write().to_string())).await?;
        Ok(answer)
    }

    /// The queues the person may see; a manager sees those of its own list too.
    pub(crate) async fn list(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::ListQueue>,
        request: ListQueueRequest,
    ) -> Result<ListQueueResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let wanted = request.kind.as_ref().map(Code::as_str);
        let queues = self.peers.queues_of(principal).await?;
        let kinds: Vec<String> = queues
            .iter()
            .map(|k| k.code())
            .filter(|k| wanted.is_none_or(|w| w == *k))
            .map(str::to_owned)
            .collect();
        let amber = amber_percent(&*self.peers)?;
        let state = request.state.map(state_word);
        let cursor = request.cursor.as_ref().map(|c| c.as_str().to_owned());
        let mut rows = context
            .read_boxed(|rx| {
                let (kinds, cursor) = (kinds.clone(), cursor.clone());
                Box::pin(async move {
                    let values = (&kinds[..], amber, state, cursor.as_deref());
                    Ok::<_, Fault>(rx.all::<ListItems>(values).await?)
                })
            })
            .await?;
        let more = rows.len() > PAGE;
        rows.truncate(PAGE);
        let next_cursor = match rows.last() {
            Some(last) if more => Some(Token::parse(&last.12).map_err(|_| DAMAGED)?),
            _ => None,
        };
        let mut items = Vec::new();
        for (a, b, c, d, e, f, g, h, i, j, k, l, id) in rows {
            items.push(item_of(&id, (a, b, c, d, e, f, g, h, i, j, k, l))?);
        }
        let parties: Vec<PartyId> = items.iter().filter_map(|i| i.party_id).collect();
        let shut = closed(&*self.peers, context, principal, person, &parties).await?;
        items.retain(|item| !shut.iter().any(|(s, _)| item.party_id == Some(*s)));
        Ok(ListQueueResponse { items, next_cursor })
    }

    pub(crate) async fn get(
        &self,
        context: &mut Context,
        admitted: &Admitted<op::GetItem>,
        request: GetItemRequest,
    ) -> Result<GetItemResponse, Fault> {
        let principal = admitted.principal();
        let person = staff_of(principal)?;
        let id = request.item_id.as_str().to_owned();
        let item = crate::queue::read(&*self.peers, context, &id).await?;
        let queues = self.peers.queues_of(principal).await?;
        if !queues.iter().any(|k| k.code() == item.kind.as_str()) {
            return Err(not_allowed());
        }
        let role = self.role(principal, person).await?;
        let entry = self
            .entry(principal, "ops.GetItem", Some(&role))
            .subject(&item.subject_id)
            .restricted(restriction(item.kind.as_str(), item.reason_code.as_str()));
        if let Some(party) = item.party_id {
            self.open_to(context, principal, person, party, &entry)
                .await?;
        }
        let (comments, links) = context
            .read_boxed(|rx| {
                let id = id.clone();
                Box::pin(async move {
                    let comments = rx.all::<Comments>((&id,)).await?;
                    let links = rx.all::<Links>((&id,)).await?;
                    Ok::<_, Fault>((comments, links))
                })
            })
            .await?;
        self.log(context, entry.party(item.party_id)).await?;
        Ok(GetItemResponse {
            item,
            comments: comments
                .iter()
                .map(|(note,)| PrivateTextId::parse(note).map_err(|_| DAMAGED))
                .collect::<Result<_, _>>()?,
            links: links
                .iter()
                .map(|(other,)| Code::parse(other).map_err(|_| DAMAGED))
                .collect::<Result<_, _>>()?,
        })
    }
}
