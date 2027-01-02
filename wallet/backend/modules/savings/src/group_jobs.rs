// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What happens without a person asking: execution of approved requests, dues, rotation,
//! closing, events of other modules (`SAV-046` to `SAV-049`, `SAV-052` to `SAV-054`).

use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, PartyId, SavingsGroupId, WalletId};
use kit_money::{Currency, Money};
use serde::Deserialize;

use serde_json::Value;

use crate::common::{id, read_row, rid, row};
use crate::fault::{Fault, refusal};
use crate::group::changed;
use crate::group_money::{object, requested};
use crate::group_view::{outcome, parsed, view_in};
use crate::ports::{GroupPart, MoveKind, Moved, Outside, Transfer};
use crate::queries::{
    ApprovedBy, ClaimRequest, CloseGroupNow, CloseReady, ExecutingRequests, FinishLine, FollowVote,
    MarkDispute, MemberDied, NoteContribution, OpenGroups, TickGroup, WaitingLines,
};
use crate::rules::uuid_text;
use crate::tell::{SavingsEvent, tell, whose};
use crate::{
    SavingsError, SavingsGroupContributionDue, SavingsGroupContributionMissed,
    SavingsGroupPayoutDecided, SavingsModule, SavingsVote,
};

/// A completed contribution, as `movement.completed` tells it.
#[derive(Clone, Copy, Debug)]
pub struct GroupContribution {
    /// The group.
    pub group: SavingsGroupId,
    /// The member who paid.
    pub member: PartyId,
    /// The movement.
    pub movement: MovementId,
    /// The amount.
    pub amount: Money,
}

#[derive(Deserialize)]
struct Line {
    party: String,
    amount: i64,
    group: String,
    wallet: String,
    currency: String,
    approvals: Vec<(String, String)>,
}

/// One thing that the calendar has done.
#[derive(Deserialize)]
struct Told {
    kind: String,
    party: Option<String>,
    request: Option<String>,
    amount: Option<i64>,
    state: Option<String>,
}

impl<O: Outside> SavingsModule<O> {
    /// Executes a request that has its approvals, each line once. An answer that does not
    /// come leaves it `executing` for the next run.
    pub(crate) async fn execute(&self, ctx: &mut Context, request: RowId) -> Result<(), Fault> {
        let approvers = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<ApprovedBy>((request,)).await?) })
            })
            .await?;
        // Who is restricted or closed by now no longer counts (`SAV-057`).
        let mut barred = Vec::new();
        for (party,) in approvers {
            if !self.outside.may_take_part(id!(PartyId, &party)?).await? {
                barred.push(party);
            }
        }
        let barred = barred.join(",");
        let days = self.waiting_days();
        self.boundaries
            .step_boundary(Boundary::new("GroupPayout", "claim", Moment::BeforeChange));
        let claimed = ctx
            .transaction_boxed(Cause::operation("savings.ClaimPayout"), |tx| {
                let barred = &barred;
                Box::pin(async move {
                    let params = (request, days, barred.as_str());
                    let done = tx.optional::<ClaimRequest>(params).await?;
                    Ok::<_, Fault>(done.ok_or(Fault::Damaged)?.0)
                })
            })
            .await?;
        match claimed.as_str() {
            "WAIT" | "DONE" => return Ok(()),
            word => outcome(word)?,
        }
        let lines = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<WaitingLines>((request,)).await?) })
            })
            .await?;
        for (text,) in lines {
            self.pay_line(ctx, request, read_row(&text)?).await?;
        }
        Ok(())
    }

    async fn pay_line(&self, ctx: &mut Context, request: RowId, line: Line) -> Result<(), Fault> {
        let member = id!(PartyId, &line.party)?;
        let group = id!(SavingsGroupId, &line.group)?;
        let currency = Currency::parse(&line.currency).map_err(|_| Fault::Damaged)?;
        let asked = uuid_text(*request.as_bytes());
        let key = format!("group|{asked}|{}", line.party);
        let moved = match self.outside.outcome(&key).await? {
            Some(moved) => moved,
            None => match self.outside.own_wallet(member, currency).await? {
                None => Moved::Refused,
                Some(to) => {
                    let mut approvals = Vec::new();
                    for (party, approval) in line.approvals {
                        approvals.push((id!(PartyId, &party)?, approval));
                    }
                    let zero = Money::new(currency, 0);
                    let transfer = Transfer {
                        key,
                        kind: MoveKind::GroupPayout,
                        from: Some(id!(WalletId, &line.wallet)?),
                        to: Some(to),
                        object: object(group)?,
                        group: Some(GroupPart {
                            group,
                            member,
                            request: Some(asked.clone()),
                            approvals,
                        }),
                        amount: Money::new(currency, line.amount),
                        interest: zero,
                        tax: zero,
                    };
                    self.boundaries.step_boundary(Boundary::new(
                        "GroupPayout",
                        "submit",
                        Moment::BeforeSending,
                    ));
                    self.outside.submit(&transfer).await?
                }
            },
        };
        let movement = match moved {
            Moved::Done(movement) => Some(rid!(movement)),
            Moved::Refused | Moved::Stopped => None,
        };
        let amount = Money::new(currency, line.amount);
        self.boundaries
            .step_boundary(Boundary::new("GroupPayout", "finish", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("savings.FinishPayout"), |tx| {
            let asked = &asked;
            Box::pin(async move {
                let params = (request, rid!(member), movement);
                let done = tx.optional::<FinishLine>(params).await?;
                let state = done.ok_or(Fault::Damaged)?.0;
                if state == "paid" || state == "failed" {
                    let event = SavingsGroupPayoutDecided {
                        party_ids: whose(tx, rid!(group)).await?,
                        group_id: group,
                        request_id: kit_contract::UuidText::parse(asked)
                            .map_err(|_| Fault::Damaged)?,
                        amount,
                        state: crate::goals::code(&state)?,
                    };
                    tell(tx, group, SavingsEvent::GroupPayoutDecided(event)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Inside the transaction of a vote that has passed: what it does to money and state.
    pub(crate) async fn after_vote(
        &self,
        tx: &mut Tx<'_>,
        vote: &SavingsVote,
    ) -> Result<(), Fault> {
        if vote.passed != Some(true) {
            return Ok(());
        }
        let asked = row(&vote.id.to_string()).ok_or(Fault::Damaged)?;
        let done = tx
            .optional::<FollowVote>((asked, self.approval_hours()))
            .await?;
        outcome(&done.ok_or(Fault::Damaged)?.0)?;
        let view = parsed(&view_in(tx, vote.group_id).await?)?;
        let state = view
            .get("state")
            .and_then(Value::as_str)
            .ok_or(Fault::Damaged)?;
        let state = state.trim_start_matches("SAVINGS_GROUP_STATE_");
        changed(tx, vote.group_id, &state.to_ascii_lowercase(), None).await
    }

    /// The daily and hourly work of all groups. Safe to repeat.
    ///
    /// # Errors
    /// The general refusal if the database or another module cannot answer; what is open
    /// stays open for the next call.
    pub async fn run_groups(
        &self,
        ctx: &mut Context,
    ) -> Result<(), kit_contract::Refusal<SavingsError>> {
        self.groups_run(ctx).await.map_err(refusal)
    }

    async fn groups_run(&self, ctx: &mut Context) -> Result<(), Fault> {
        let mut after = None;
        loop {
            let page = ctx
                .read_boxed(|rx| {
                    Box::pin(async move { Ok::<_, Fault>(rx.all::<OpenGroups>((after,)).await?) })
                })
                .await?;
            let Some((last,)) = page.last() else { break };
            after = row(last);
            for (group,) in &page {
                let group = id!(SavingsGroupId, group)?;
                self.tick(ctx, group).await?;
                self.close_if_empty(ctx, group).await?;
            }
        }
        let open = ctx
            .read_boxed(|rx| {
                Box::pin(async move { Ok::<_, Fault>(rx.all::<ExecutingRequests>(()).await?) })
            })
            .await?;
        for (request,) in open {
            self.execute(ctx, row(&request).ok_or(Fault::Damaged)?)
                .await?;
        }
        Ok(())
    }

    async fn tick(&self, ctx: &mut Context, group: SavingsGroupId) -> Result<(), Fault> {
        let settings = self.outside.settings().groups;
        let today = self.outside.today().to_string();
        let view = self.read_group(ctx, None, group).await?;
        let view = parsed(&view)?;
        let currency = view
            .get("currency")
            .and_then(Value::as_str)
            .ok_or(Fault::Damaged)?
            .to_owned();
        self.boundaries
            .step_boundary(Boundary::new("RunGroups", "tick", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("savings.RunGroups"), |tx| {
            let (today, currency) = (&today, &currency);
            Box::pin(async move {
                let params = (
                    rid!(group),
                    today.as_str(),
                    i64::from(settings.forming_days),
                    i64::from(settings.invitation_days),
                    i64::from(settings.approval_hours),
                );
                let done = tx.optional::<TickGroup>(params).await?;
                let done = done.ok_or(Fault::Damaged)?.0;
                let list: Vec<Told> = read_row(&done)?;
                for told in list {
                    tell_one(tx, group, currency, told).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Closes a group that is closing and has nothing left: the wallet only at zero, which
    /// `wallets` checks itself (`SAV-053`).
    async fn close_if_empty(&self, ctx: &mut Context, group: SavingsGroupId) -> Result<(), Fault> {
        let ready = ctx
            .read_boxed(|rx| {
                Box::pin(
                    async move { Ok::<_, Fault>(rx.optional::<CloseReady>((rid!(group),)).await?) },
                )
            })
            .await?;
        let Some((wallet,)) = ready else {
            return Ok(());
        };
        self.boundaries.step_boundary(Boundary::new(
            "RunGroups",
            "close_wallet",
            Moment::BeforeSending,
        ));
        if !self.outside.close_pot(id!(WalletId, &wallet)?).await? {
            return Ok(());
        }
        self.boundaries
            .step_boundary(Boundary::new("RunGroups", "close", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("savings.CloseGroup"), |tx| {
            Box::pin(async move {
                let done = tx.optional::<CloseGroupNow>((rid!(group),)).await?;
                if done.ok_or(Fault::Damaged)?.0 == "OK" {
                    changed(tx, group, "closed", None).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// Takes a completed contribution over. A second delivery has no effect.
    ///
    /// # Errors
    /// `WLT-0004` for an unknown group; the general refusal if the database cannot answer,
    /// and the event is delivered again.
    pub async fn group_contribution_completed(
        &self,
        ctx: &mut Context,
        done: GroupContribution,
    ) -> Result<(), kit_contract::Refusal<SavingsError>> {
        self.boundaries.step_boundary(Boundary::new(
            "GroupContribution",
            "note",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("savings.GroupContribution"), |tx| {
            Box::pin(async move {
                let params = (
                    rid!(done.group),
                    rid!(done.member),
                    rid!(done.movement),
                    done.amount.minor_units(),
                );
                let noted = tx.optional::<NoteContribution>(params).await?;
                match noted.ok_or(Fault::Damaged)?.0.as_str() {
                    "SAME" => Ok(()),
                    word => outcome(word),
                }
            })
        })
        .await
        .map_err(refusal)
    }

    /// Whether a contribution may still be made, asked by `movement` at submission.
    ///
    /// # Errors
    /// The refusal that applies; also when a module does not answer. Never a yes without one.
    pub async fn group_contribution_holds(
        &self,
        ctx: &mut Context,
        group: SavingsGroupId,
        member: PartyId,
        amount: Money,
    ) -> Result<(), kit_contract::Refusal<SavingsError>> {
        let done = async {
            self.standing(member).await?;
            self.may_contribute(ctx, group, member, amount.minor_units())
                .await?;
            Ok::<_, Fault>(())
        };
        done.await.map_err(refusal)
    }

    /// `party.statusChanged` to `deceased`: dues end, shares are kept (`SAV-052`).
    ///
    /// # Errors
    /// The general refusal if the database cannot answer; the event is delivered again.
    pub async fn member_deceased(
        &self,
        ctx: &mut Context,
        party: PartyId,
    ) -> Result<(), kit_contract::Refusal<SavingsError>> {
        self.boundaries.step_boundary(Boundary::new(
            "MemberDeceased",
            "note",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("savings.MemberDeceased"), |tx| {
            Box::pin(async move {
                tx.optional::<MemberDied>((rid!(party),)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
        .map_err(refusal)
    }

    /// `support` has opened or ended a dispute on a line of a group (`SAV-054`).
    ///
    /// # Errors
    /// The general refusal if the database cannot answer; the event is delivered again.
    pub async fn group_line_disputed(
        &self,
        ctx: &mut Context,
        movement: MovementId,
        open: bool,
    ) -> Result<(), kit_contract::Refusal<SavingsError>> {
        self.boundaries
            .step_boundary(Boundary::new("GroupDispute", "mark", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::operation("savings.GroupDispute"), |tx| {
            Box::pin(async move {
                tx.optional::<MarkDispute>((rid!(movement), open)).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
        .map_err(refusal)
    }
}

async fn tell_one(
    tx: &mut Tx<'_>,
    group: SavingsGroupId,
    currency: &str,
    told: Told,
) -> Result<(), Fault> {
    let amount = || {
        let units = told.amount.ok_or(Fault::Damaged)?;
        let currency = Currency::parse(currency).map_err(|_| Fault::Damaged)?;
        Ok::<_, Fault>(Money::new(currency, units))
    };
    let party = || id!(PartyId, told.party.as_deref().ok_or(Fault::Damaged)?);
    match told.kind.as_str() {
        "due" => {
            let event = SavingsGroupContributionDue {
                group_id: group,
                party_id: party()?,
                amount: amount()?,
            };
            tell(tx, group, SavingsEvent::GroupContributionDue(event)).await
        }
        "missed" => {
            let event = SavingsGroupContributionMissed {
                group_id: group,
                party_id: party()?,
                amount: amount()?,
            };
            tell(tx, group, SavingsEvent::GroupContributionMissed(event)).await
        }
        "requested" => {
            let request = told.request.as_deref().and_then(row);
            let request = request.ok_or(Fault::Damaged)?;
            requested(tx, group, request, amount()?, "approving").await
        }
        "state" => {
            let state = told.state.as_deref().ok_or(Fault::Damaged)?;
            changed(tx, group, state, None).await
        }
        _ => Err(Fault::Damaged),
    }
}
