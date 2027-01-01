// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Groups: founding, rules with a version, acceptance, votes and the drawn order
//! (`SAV-040` to `SAV-044`, `SAV-055`, `SAV-057`). The rules stand in the database.

use kit_contract::{Admitted, Approval, Declared, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, SavingsGroupId};

use serde_json::Value;

use crate::common::{Once, id, person, rid};
use crate::fault::{Fault, NOT_FOUND};
use crate::group_view::{accepted, belongs, named, outcome, parsed, view_in, vote_in};
use crate::ports::Outside;
use crate::queries::{
    AcceptRules, CancelGroupNow, CastBallot, GroupView, GroupsOf, InviteParty, NewGroup,
    OpenBallot, ProposeGroupRules, SetGroupWallet, VoteOfKey, VotesOf,
};
use crate::rules::{fresh_id, uuid_text};
use crate::tell::{SavingsEvent, tell, whose};
use crate::{
    AcceptInvitationRequest, AcceptInvitationResponse, CancelGroupRequest, CancelGroupResponse,
    CastVoteRequest, CastVoteResponse, CreateGroupRequest, CreateGroupResponse, GetGroupRequest,
    GetGroupResponse, InviteMemberRequest, InviteMemberResponse, ListGroupsRequest,
    ListGroupsResponse, OpenVoteRequest, OpenVoteResponse, ProposeRulesRequest,
    ProposeRulesResponse, SavingsGroupChanged, SavingsGroupInvited, SavingsGroupKind,
    SavingsGroupVoteOpened, SavingsModule, SavingsRole, SavingsVoteSubject, op,
};

/// The groups of one page.
const PAGE: u32 = 50;

const fn kind_word(kind: SavingsGroupKind) -> &'static str {
    match kind {
        SavingsGroupKind::Rotating => "rotating",
        SavingsGroupKind::Shared => "shared",
        SavingsGroupKind::MutualAid => "mutual_aid",
    }
}

const fn role_word(role: SavingsRole) -> &'static str {
    match role {
        SavingsRole::Chair => "chair",
        SavingsRole::Treasurer => "treasurer",
        SavingsRole::Member => "member",
    }
}

const fn subject_word(subject: SavingsVoteSubject) -> &'static str {
    match subject {
        SavingsVoteSubject::Rules => "rules",
        SavingsVoteSubject::Expulsion => "expulsion",
        SavingsVoteSubject::Admission => "admission",
        SavingsVoteSubject::Close => "close",
        SavingsVoteSubject::Continue => "continue",
    }
}

/// Tells that a group or a member of it has changed.
pub(crate) async fn changed(
    tx: &mut Tx<'_>,
    group: SavingsGroupId,
    state: &str,
    party: Option<PartyId>,
) -> Result<(), Fault> {
    let party_ids = match party {
        Some(_) => Vec::new(),
        None => whose(tx, rid!(group)).await?,
    };
    let event = SavingsGroupChanged {
        party_ids,
        group_id: group,
        state: crate::goals::code(state)?,
        party_id: party,
    };
    tell(tx, group, SavingsEvent::GroupChanged(event)).await
}

/// The first answer of the key inside a transaction of the caller, or the request's own key.
pub(crate) async fn once_in<O: Declared, A: Wire>(
    tx: &mut Tx<'_>,
    admitted: &Admitted<O>,
    request: &O::Request,
) -> Result<(Once, Option<A>), Fault> {
    let once = Once::of(admitted, request)?;
    let first = once.first(tx).await?;
    Ok((once, first))
}

impl<O: Outside> SavingsModule<O> {
    pub(crate) async fn create_group_flow(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CreateGroup>,
        request: CreateGroupRequest,
    ) -> Result<CreateGroupResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = self.earlier(ctx, &once).await? {
            return Ok(first);
        }
        let party = person(admitted)?;
        self.standing(party).await?;
        self.own_text(party, request.name_ref).await?;
        let id = rid!(SavingsGroupId::new(&*self.clock, &*self.random));
        let name = rid!(request.name_ref);
        let currency = request.currency.code().to_owned();
        let key = once.request_key();
        self.boundaries
            .step_boundary(Boundary::new("CreateGroup", "insert", Moment::BeforeChange));
        let group = ctx
            .transaction_boxed(Cause::operation("savings.CreateGroup"), |tx| {
                let (once, key, currency) = (&once, &key, &currency);
                let kind = kind_word(request.kind);
                Box::pin(async move {
                    let params = (id, kind, name, currency.as_str(), rid!(party));
                    let params = (
                        params.0,
                        params.1,
                        params.2,
                        params.3,
                        params.4,
                        key.as_str(),
                        once.content.as_str(),
                    );
                    let made = tx.optional::<NewGroup>(params).await?;
                    let made = made.ok_or(Fault::Damaged)?.0;
                    if made == "KEY_REUSED" {
                        outcome(&made)?;
                    }
                    id!(SavingsGroupId, &made)
                })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "CreateGroup",
            "wallet",
            Moment::BeforeSending,
        ));
        let wallet = self
            .outside
            .open_group_wallet(group, request.currency)
            .await?;
        self.boundaries
            .step_boundary(Boundary::new("CreateGroup", "keep", Moment::BeforeChange));
        let view = ctx
            .transaction_boxed(Cause::operation("savings.CreateGroup"), |tx| {
                Box::pin(async move {
                    let params = (rid!(group), rid!(wallet));
                    tx.optional::<SetGroupWallet>(params).await?;
                    view_in(tx, group).await
                })
            })
            .await?;
        let group = self.shown_group(&view).await?;
        self.kept(ctx, &once, CreateGroupResponse { group }).await
    }

    pub(crate) async fn propose_rules_flow(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ProposeRules>,
        request: ProposeRulesRequest,
    ) -> Result<ProposeRulesResponse, Fault> {
        let (once, first) = once_in(tx, admitted, &request).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let party = person(admitted)?;
        self.standing(party).await?;
        let rules = request.write();
        let rules = rules.get("rules").ok_or(Fault::Damaged)?.to_string();
        let mut secret = [0_u8; 32];
        self.random.fill(&mut secret);
        let secret = hex(&secret);
        let today = self.outside.today().to_string();
        let params = (
            rid!(request.group_id),
            rid!(party),
            rules.as_str(),
            secret.as_str(),
            today.as_str(),
        );
        let done = tx.optional::<ProposeGroupRules>(params).await?;
        outcome(&done.ok_or(Fault::Damaged)?.0)?;
        let group = self
            .shown_group(&view_in(tx, request.group_id).await?)
            .await?;
        let answer = ProposeRulesResponse { group };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn invite_member_flow(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::InviteMember>,
        request: InviteMemberRequest,
    ) -> Result<InviteMemberResponse, Fault> {
        let (once, first) = once_in(tx, admitted, &request).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let party = person(admitted)?;
        self.standing(party).await?;
        self.standing(request.party_id).await?;
        let group_id = request.group_id;
        let params = (
            rid!(group_id),
            rid!(party),
            rid!(request.party_id),
            role_word(request.role),
            i64::from(self.outside.settings().groups.max_members),
            admitted.demand(&[Approval::Approve]).is_ok(),
        );
        let done = tx.optional::<InviteParty>(params).await?;
        outcome(&done.ok_or(Fault::Damaged)?.0)?;
        let invited = SavingsGroupInvited {
            group_id,
            party_id: request.party_id,
        };
        tell(tx, group_id, SavingsEvent::GroupInvited(invited)).await?;
        let group = self.shown_group(&view_in(tx, group_id).await?).await?;
        let answer = InviteMemberResponse { group };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn accept_invitation_flow(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AcceptInvitation>,
        request: AcceptInvitationRequest,
    ) -> Result<AcceptInvitationResponse, Fault> {
        let (once, first) = once_in(tx, admitted, &request).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let party = person(admitted)?;
        self.standing(party).await?;
        let written = request.write();
        let number = written
            .get("drawNumber")
            .and_then(Value::as_str)
            .ok_or(Fault::Damaged)?;
        let group_id = request.group_id;
        let params = (
            rid!(group_id),
            rid!(party),
            i64::from(request.rules_version),
            number,
        );
        let done = tx.optional::<AcceptRules>(params).await?;
        outcome(&done.ok_or(Fault::Damaged)?.0)?;
        let view = view_in(tx, group_id).await?;
        let state = parsed(&view)?;
        let state = state
            .get("state")
            .and_then(Value::as_str)
            .ok_or(Fault::Damaged)?;
        let started = state == "SAVINGS_GROUP_STATE_ACTIVE";
        let state = if started { "active" } else { "forming" };
        changed(tx, group_id, state, Some(party)).await?;
        let group = self.shown_group(&view).await?;
        let answer = AcceptInvitationResponse { group };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn cancel_group_flow(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CancelGroup>,
        request: CancelGroupRequest,
    ) -> Result<CancelGroupResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = self.earlier(ctx, &once).await? {
            return Ok(first);
        }
        let party = person(admitted)?;
        self.standing(party).await?;
        let approved = admitted.demand(&[Approval::Approve]).is_ok();
        let group = request.group_id;
        self.boundaries
            .step_boundary(Boundary::new("CancelGroup", "cancel", Moment::BeforeChange));
        let view = ctx
            .transaction_boxed(Cause::operation("savings.CancelGroup"), |tx| {
                Box::pin(async move {
                    let params = (rid!(group), rid!(party), approved);
                    let done = tx.optional::<CancelGroupNow>(params).await?;
                    let done = done.ok_or(Fault::Damaged)?.0;
                    // A repeat finds the group cancelled by the same chair.
                    if done == "OK" {
                        changed(tx, group, "cancelled", None).await?;
                    } else if done != "CANCELLED" {
                        outcome(&done)?;
                    }
                    view_in(tx, group).await
                })
            })
            .await?;
        let group = self.shown_group(&view).await?;
        self.kept(ctx, &once, CancelGroupResponse { group }).await
    }

    /// A group as a member or staff see it; anybody else learns nothing of it (`SAV-044`).
    pub(crate) async fn read_group(
        &self,
        ctx: &mut Context,
        party: Option<PartyId>,
        group: SavingsGroupId,
    ) -> Result<String, Fault> {
        let group = rid!(group);
        let view = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<GroupView>((group,)).await?) })
            })
            .await?;
        let view = view.ok_or(NOT_FOUND)?.0;
        match party {
            Some(party) if !belongs(&view, party)? => Err(NOT_FOUND),
            _ => Ok(view),
        }
    }

    pub(crate) async fn get_group_flow(
        &self,
        ctx: &mut Context,
        party: Option<PartyId>,
        request: GetGroupRequest,
    ) -> Result<GetGroupResponse, Fault> {
        let view = self.read_group(ctx, party, request.group_id).await?;
        let group = rid!(request.group_id);
        let votes = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<VotesOf>((group,)).await?) })
            })
            .await?;
        let mut shown = Vec::new();
        for (text,) in votes {
            let mut value = parsed(&text)?;
            named(&mut value)?;
            shown.push(accepted(value)?);
        }
        Ok(GetGroupResponse {
            group: self.shown_group(&view).await?,
            requests: self.requests_of(ctx, request.group_id).await?,
            votes: shown,
        })
    }

    pub(crate) async fn list_groups_flow(
        &self,
        ctx: &mut Context,
        party: PartyId,
        request: ListGroupsRequest,
    ) -> Result<ListGroupsResponse, Fault> {
        let size = request.page_size.unwrap_or(PAGE).clamp(1, PAGE);
        let after = request.page_token.as_ref().map(|token| {
            let id = SavingsGroupId::parse(token.as_str());
            id.map(|id| rid!(id)).map_err(|_| NOT_FOUND)
        });
        let after = after.transpose()?;
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    let params = (rid!(party), after, i64::from(size));
                    Ok::<_, Fault>(rx.all::<GroupsOf>(params).await?)
                })
            })
            .await?;
        let full = u32::try_from(rows.len()) == Ok(size);
        let mut groups = Vec::new();
        for (view,) in rows {
            groups.push(self.shown_group(&view).await?);
        }
        let next = groups
            .last()
            .filter(|_| full)
            .map(|g| kit_contract::Token::parse(&g.id.to_string()).map_err(|_| Fault::Damaged));
        Ok(ListGroupsResponse {
            next_page_token: next.transpose()?,
            groups,
        })
    }

    pub(crate) async fn open_vote_flow(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::OpenVote>,
        request: OpenVoteRequest,
    ) -> Result<OpenVoteResponse, Fault> {
        let (once, first) = once_in(tx, admitted, &request).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let party = person(admitted)?;
        self.standing(party).await?;
        let written = request.write();
        let rules = written.get("rules").map(ToString::to_string);
        let id = fresh_id(&*self.clock, &*self.random);
        let key = once.request_key();
        let today = self.outside.today().to_string();
        let params = (
            id,
            rid!(request.group_id),
            rid!(party),
            subject_word(request.subject),
            request.party_id.map(|p| rid!(p)),
            rules.as_deref(),
            key.as_str(),
            today.as_str(),
        );
        let done = tx.optional::<OpenBallot>(params).await?;
        outcome(&done.ok_or(Fault::Damaged)?.0)?;
        let made = tx.optional::<VoteOfKey>((key.as_str(),)).await?;
        let made = crate::common::row(&made.ok_or(Fault::Damaged)?.0).ok_or(Fault::Damaged)?;
        let vote: crate::SavingsVote = accepted(vote_in(tx, made).await?)?;
        let opened = SavingsGroupVoteOpened {
            party_ids: whose(tx, rid!(request.group_id)).await?,
            group_id: request.group_id,
            vote_id: kit_contract::UuidText::parse(&uuid_text(*made.as_bytes()))
                .map_err(|_| Fault::Damaged)?,
            deadline: vote.deadline,
        };
        tell(tx, request.group_id, SavingsEvent::GroupVoteOpened(opened)).await?;
        let answer = OpenVoteResponse { vote };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn cast_vote_flow(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CastVote>,
        request: CastVoteRequest,
    ) -> Result<CastVoteResponse, Fault> {
        let (once, first) = once_in(tx, admitted, &request).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let party = person(admitted)?;
        self.standing(party).await?;
        self.pin_of_vote(admitted, party).await?;
        let approval = admitted.evidence().approval();
        let approval = approval.ok_or(Fault::Damaged)?.id().to_string();
        let vote: RowId = crate::common::row(&request.vote_id.to_string()).ok_or(Fault::Damaged)?;
        let params = (vote, rid!(party), request.yes, approval.as_str());
        let done = tx.optional::<CastBallot>(params).await?;
        outcome(&done.ok_or(Fault::Damaged)?.0)?;
        let vote = accepted(vote_in(tx, vote).await?)?;
        self.after_vote(tx, &vote).await?;
        let answer = CastVoteResponse { vote };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .flat_map(|b| [b >> 4, b & 15])
        .fold(String::new(), |mut text, digit| {
            text.extend(char::from_digit(u32::from(digit), 16));
            text
        })
}
