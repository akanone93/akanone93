// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Contributions and the requests that take money out of a group (`SAV-044` to `SAV-046`,
//! `SAV-056`), leaving, the receiver on death and the stop of staff.

use kit_contract::{Admitted, Approval};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{PartyId, SavingsGroupId, SavingsId};
use kit_money::Money;
use serde_json::Value;

use crate::common::{Once, id, person, rid, row};
use crate::fault::{Fault, NOT_FOUND};
use crate::group::{changed, once_in};
use crate::group_view::{accepted, belongs, named, outcome, parsed, view_in};
use crate::ports::{GroupPart, MoveKind, Outside, Transfer, WalletRole};
use crate::queries::{
    AskPayout, Decide, EntriesOf, LeaveGroupNow, MayContribute, NameNominee, ReleaseShare,
    RequestView, RequestsOf, SetFrozen,
};
use crate::rules::{fresh_id, uuid_text};
use crate::tell::{SavingsEvent, tell, whose};
use crate::{
    DecideGroupRequestRequest, DecideGroupRequestResponse, FreezeGroupRequest, FreezeGroupResponse,
    LeaveGroupRequest, LeaveGroupResponse, ListGroupEntriesRequest, ListGroupEntriesResponse,
    PrepareGroupContributionRequest, PrepareGroupContributionResponse, ReleaseDeceasedShareRequest,
    ReleaseDeceasedShareResponse, RequestGroupPayoutRequest, RequestGroupPayoutResponse,
    SavingsError, SavingsGroupRequest, SavingsGroupWithdrawalRequested, SavingsModule,
    SavingsRequestKind, SetNomineeRequest, SetNomineeResponse, UnfreezeGroupRequest,
    UnfreezeGroupResponse, op,
};

/// The entries of one page.
const PAGE: u32 = 100;

/// The group as an object of a movement.
pub(crate) fn object(group: SavingsGroupId) -> Result<SavingsId, Fault> {
    SavingsId::from_bytes(group.to_bytes()).map_err(|_| Fault::Damaged)
}

impl<O: Outside> SavingsModule<O> {
    pub(crate) fn waiting_days(&self) -> i64 {
        i64::from(self.outside.settings().groups.officer_waiting_days)
    }

    pub(crate) fn approval_hours(&self) -> i64 {
        i64::from(self.outside.settings().groups.approval_hours)
    }

    /// One request with its approvals as they count now.
    pub(crate) async fn request(
        &self,
        ctx: &mut Context,
        request: RowId,
    ) -> Result<SavingsGroupRequest, Fault> {
        let days = self.waiting_days();
        let found = ctx
            .read_boxed(|rx| {
                Box::pin(async move {
                    Ok::<_, Fault>(rx.optional::<RequestView>((request, days)).await?)
                })
            })
            .await?;
        shown_request(&found.ok_or(NOT_FOUND)?.0)
    }

    pub(crate) async fn requests_of(
        &self,
        ctx: &mut Context,
        group: SavingsGroupId,
    ) -> Result<Vec<SavingsGroupRequest>, Fault> {
        let days = self.waiting_days();
        let group = rid!(group);
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<RequestsOf>((group, days)).await?) })
            })
            .await?;
        rows.iter().map(|(text,)| shown_request(text)).collect()
    }

    /// Whether this contribution may be made now (`SAV-056`).
    pub(crate) async fn may_contribute(
        &self,
        ctx: &mut Context,
        group: SavingsGroupId,
        party: PartyId,
        amount: i64,
    ) -> Result<Value, Fault> {
        let view = self.read_group(ctx, Some(party), group).await?;
        let shown = self.shown_group(&view).await?;
        let max = self.outside.settings().groups.balance_max;
        let params = (
            rid!(group),
            rid!(party),
            amount,
            shown.balance.minor_units(),
            max,
        );
        let word = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.optional::<MayContribute>(params).await?) })
            })
            .await?;
        outcome(&word.ok_or(Fault::Damaged)?.0)?;
        parsed(&view)
    }

    pub(crate) async fn prepare_group_flow(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PrepareGroupContribution>,
        request: PrepareGroupContributionRequest,
    ) -> Result<PrepareGroupContributionResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = self.earlier(ctx, &once).await? {
            return Ok(first);
        }
        let party = person(admitted)?;
        self.standing(party).await?;
        let amount = request.amount.minor_units();
        let view = self
            .may_contribute(ctx, request.group_id, party, amount)
            .await?;
        let source = self.facts(request.source_wallet_id).await?;
        if source.owner != party || source.role != WalletRole::Own {
            return Err(NOT_FOUND);
        }
        let currency = view
            .get("currency")
            .and_then(Value::as_str)
            .ok_or(Fault::Damaged)?;
        if source.currency.code() != currency || request.amount.currency() != source.currency {
            return Err(GeneralError::NotAllowed.into());
        }
        let wallet = view
            .get("walletId")
            .and_then(Value::as_str)
            .ok_or(Fault::Damaged)?;
        let zero = Money::new(source.currency, 0);
        let transfer = Transfer {
            key: once.request_key(),
            kind: MoveKind::GroupContribution,
            from: Some(request.source_wallet_id),
            to: Some(id!(kit_ids::WalletId, wallet)?),
            object: object(request.group_id)?,
            group: Some(GroupPart {
                group: request.group_id,
                member: party,
                request: None,
                approvals: Vec::new(),
            }),
            amount: request.amount,
            interest: zero,
            tax: zero,
        };
        self.boundaries.step_boundary(Boundary::new(
            "PrepareGroupContribution",
            "quote",
            Moment::BeforeSending,
        ));
        let quote = self.outside.quote(&transfer).await?;
        let answer = PrepareGroupContributionResponse {
            quote_id: quote.ok_or(SavingsError::GroupState)?,
            amount: request.amount,
        };
        self.kept(ctx, &once, answer).await
    }

    pub(crate) async fn request_payout_flow(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RequestGroupPayout>,
        request: RequestGroupPayoutRequest,
    ) -> Result<RequestGroupPayoutResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = self.earlier(ctx, &once).await? {
            return Ok(first);
        }
        let party = person(admitted)?;
        self.standing(party).await?;
        self.standing(request.receiver_party_id).await?;
        if let Some(reason) = request.reason_ref {
            self.own_text(party, reason).await?;
        }
        let view = self.read_group(ctx, Some(party), request.group_id).await?;
        let group = self.shown_group(&view).await?;
        let amount = request.amount;
        if amount.currency() != group.balance.currency()
            || amount.minor_units() > group.balance.minor_units()
        {
            return Err(SavingsError::GroupFunds.into());
        }
        let kind = match request.kind {
            SavingsRequestKind::RotationPayout => "rotation_payout",
            SavingsRequestKind::Aid => "aid",
            // Refunds and share-outs arise from leaving and closing alone.
            _ => return Err(SavingsError::NotGroupAllowed.into()),
        };
        let fresh = fresh_id(&*self.clock, &*self.random);
        let key = once.request_key();
        let hours = self.approval_hours();
        let group_id = request.group_id;
        let params = (
            rid!(group_id),
            rid!(party),
            rid!(request.receiver_party_id),
            request.reason_ref.map(|r| rid!(r)),
        );
        self.boundaries.step_boundary(Boundary::new(
            "RequestGroupPayout",
            "insert",
            Moment::BeforeChange,
        ));
        let made = ctx
            .transaction_boxed(Cause::operation("savings.RequestGroupPayout"), |tx| {
                let key = &key;
                Box::pin(async move {
                    let (group, actor, receiver, reason) = params;
                    let asked = (
                        fresh,
                        group,
                        actor,
                        kind,
                        receiver,
                        amount.minor_units(),
                        reason,
                        hours,
                        key.as_str(),
                    );
                    let done = tx.optional::<AskPayout>(asked).await?;
                    let done = done.ok_or(Fault::Damaged)?.0;
                    let Some(made) = row(&done) else {
                        outcome(&done)?;
                        return Err(Fault::Damaged);
                    };
                    if made == fresh {
                        requested(tx, group_id, made, amount, "approving").await?;
                    }
                    Ok(made)
                })
            })
            .await?;
        let answer = RequestGroupPayoutResponse {
            request: self.request(ctx, made).await?,
        };
        self.kept(ctx, &once, answer).await
    }

    pub(crate) async fn decide_request_flow(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecideGroupRequest>,
        request: DecideGroupRequestRequest,
    ) -> Result<DecideGroupRequestResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = self.earlier(ctx, &once).await? {
            return Ok(first);
        }
        let party = person(admitted)?;
        self.standing(party).await?;
        let asked = row(&request.request_id.to_string()).ok_or(Fault::Damaged)?;
        let approval = admitted.evidence().approval().ok_or(Fault::Damaged)?;
        let (approval, content) = (approval.id().to_string(), once.content.clone());
        let days = self.waiting_days();
        self.boundaries.step_boundary(Boundary::new(
            "DecideGroupRequest",
            "decide",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("savings.DecideGroupRequest"), |tx| {
            let (approval, content) = (&approval, &content);
            Box::pin(async move {
                let params = (
                    asked,
                    rid!(party),
                    request.approve,
                    approval.as_str(),
                    content.as_str(),
                    days,
                );
                let done = tx.optional::<Decide>(params).await?;
                outcome(&done.ok_or(Fault::Damaged)?.0)
            })
        })
        .await?;
        self.execute(ctx, asked).await?;
        let answer = DecideGroupRequestResponse {
            request: self.request(ctx, asked).await?,
        };
        self.kept(ctx, &once, answer).await
    }

    pub(crate) async fn release_share_flow(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ReleaseDeceasedShare>,
        request: ReleaseDeceasedShareRequest,
    ) -> Result<ReleaseDeceasedShareResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = self.earlier(ctx, &once).await? {
            return Ok(first);
        }
        self.standing(request.receiver_party_id).await?;
        let fresh = fresh_id(&*self.clock, &*self.random);
        let key = once.request_key();
        let hours = self.approval_hours();
        let params = (
            fresh,
            rid!(request.group_id),
            rid!(request.deceased_party_id),
            rid!(request.receiver_party_id),
            hours,
        );
        self.boundaries.step_boundary(Boundary::new(
            "ReleaseDeceasedShare",
            "insert",
            Moment::BeforeChange,
        ));
        let made = ctx
            .transaction_boxed(Cause::operation("savings.ReleaseDeceasedShare"), |tx| {
                let key = &key;
                Box::pin(async move {
                    let (id, group, dead, receiver, hours) = params;
                    let asked = (id, group, dead, receiver, hours, key.as_str());
                    let done = tx.optional::<ReleaseShare>(asked).await?;
                    let done = done.ok_or(Fault::Damaged)?.0;
                    match row(&done) {
                        Some(made) => Ok(made),
                        None => Err(outcome(&done).err().unwrap_or(Fault::Damaged)),
                    }
                })
            })
            .await?;
        self.execute(ctx, made).await?;
        let answer = ReleaseDeceasedShareResponse {
            request: self.request(ctx, made).await?,
        };
        self.kept(ctx, &once, answer).await
    }

    pub(crate) async fn leave_group_flow(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::LeaveGroup>,
        request: LeaveGroupRequest,
    ) -> Result<LeaveGroupResponse, Fault> {
        let (once, first) = once_in(tx, admitted, &request).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let party = person(admitted)?;
        self.standing(party).await?;
        let group = request.group_id;
        let approved = admitted.demand(&[Approval::Approve]).is_ok();
        let params = (rid!(group), rid!(party), approved, self.approval_hours());
        let done = tx.optional::<LeaveGroupNow>(params).await?;
        outcome(&done.ok_or(Fault::Damaged)?.0)?;
        changed(tx, group, "leaving", Some(party)).await?;
        let group = self.shown_group(&view_in(tx, group).await?).await?;
        let answer = LeaveGroupResponse { group };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn set_nominee_flow(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetNominee>,
        request: SetNomineeRequest,
    ) -> Result<SetNomineeResponse, Fault> {
        let (once, first) = once_in(tx, admitted, &request).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let party = person(admitted)?;
        self.standing(party).await?;
        let group = request.group_id;
        let params = (rid!(group), rid!(party), rid!(request.nominee_party_id));
        let done = tx.optional::<NameNominee>(params).await?;
        outcome(&done.ok_or(Fault::Damaged)?.0)?;
        let group = self.shown_group(&view_in(tx, group).await?).await?;
        let answer = SetNomineeResponse { group };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    /// Stops or allows the payouts of a group; the request layer has checked the staff.
    async fn frozen(
        &self,
        tx: &mut Tx<'_>,
        group: SavingsGroupId,
        frozen: bool,
    ) -> Result<crate::SavingsGroup, Fault> {
        let done = tx.optional::<SetFrozen>((rid!(group), frozen)).await?;
        outcome(&done.ok_or(Fault::Damaged)?.0)?;
        let word = if frozen { "frozen" } else { "unfrozen" };
        changed(tx, group, word, None).await?;
        self.shown_group(&view_in(tx, group).await?).await
    }

    pub(crate) async fn freeze_group_flow(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::FreezeGroup>,
        request: FreezeGroupRequest,
    ) -> Result<FreezeGroupResponse, Fault> {
        let (once, first) = once_in(tx, admitted, &request).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let group = self.frozen(tx, request.group_id, true).await?;
        let answer = FreezeGroupResponse { group };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn unfreeze_group_flow(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::UnfreezeGroup>,
        request: UnfreezeGroupRequest,
    ) -> Result<UnfreezeGroupResponse, Fault> {
        let (once, first) = once_in(tx, admitted, &request).await?;
        if let Some(first) = first {
            return Ok(first);
        }
        let group = self.frozen(tx, request.group_id, false).await?;
        let answer = UnfreezeGroupResponse { group };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn list_entries_flow(
        &self,
        ctx: &mut Context,
        party: Option<PartyId>,
        request: ListGroupEntriesRequest,
    ) -> Result<ListGroupEntriesResponse, Fault> {
        let view = self.read_group(ctx, party, request.group_id).await?;
        if let Some(party) = party
            && !belongs(&view, party)?
        {
            return Err(NOT_FOUND);
        }
        let size = request.page_size.unwrap_or(PAGE).clamp(1, PAGE);
        let after = request.page_token.as_ref().map(|token| {
            let id = kit_ids::MovementId::parse(token.as_str());
            id.map(|id| rid!(id)).map_err(|_| NOT_FOUND)
        });
        let params = (rid!(request.group_id), after.transpose()?, i64::from(size));
        let rows = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<EntriesOf>(params).await?) })
            })
            .await?;
        let full = u32::try_from(rows.len()) == Ok(size);
        let mut entries: Vec<crate::SavingsGroupEntry> = Vec::new();
        for (text,) in rows {
            let mut value = parsed(&text)?;
            named(&mut value)?;
            entries.push(accepted(value)?);
        }
        let next = entries.last().filter(|_| full).map(|e| {
            let token = kit_contract::Token::parse(&e.movement_id.to_string());
            token.map_err(|_| Fault::Damaged)
        });
        Ok(ListGroupEntriesResponse {
            next_page_token: next.transpose()?,
            entries,
        })
    }
}

fn shown_request(text: &str) -> Result<SavingsGroupRequest, Fault> {
    let mut value = parsed(text)?;
    named(&mut value)?;
    accepted(value)
}

/// Tells that a payout was asked for.
pub(crate) async fn requested(
    tx: &mut Tx<'_>,
    group: SavingsGroupId,
    request: RowId,
    amount: Money,
    state: &str,
) -> Result<(), Fault> {
    let event = SavingsGroupWithdrawalRequested {
        party_ids: whose(tx, rid!(group)).await?,
        group_id: group,
        request_id: kit_contract::UuidText::parse(&uuid_text(*request.as_bytes()))
            .map_err(|_| Fault::Damaged)?,
        amount,
        state: crate::goals::code(state)?,
    };
    tell(tx, group, SavingsEvent::GroupWithdrawalRequested(event)).await
}
