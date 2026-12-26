// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Votes, withdrawal and comments (BUS-011 to BUS-014, BUS-020, BUS-022, BUS-027). The right
//! of the person is asked in the transaction that writes; the database counts.

use kit_contract::{Admitted, Approval, Channel, Halt};
use kit_db::{Cause, Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_money::Money;
use serde_json::{Value, json};

use crate::access::{Acting, Member, Touches, member_in, names_of};
use crate::module::{accept, acting, said};
use crate::once::Once;
use crate::orders::{order_state, parsed, refused, tell_order};
use crate::queries::{CastVote, Comment, OrderFacts, WithdrawTheOrder};
use crate::{
    AddCommentRequest, AddCommentResponse, BusinessDecision, BusinessError, BusinessModule,
    BusinessOrderState, DecideApprovalRequest, DecideApprovalResponse, Fault, WithdrawOrderRequest,
    WithdrawOrderResponse, op,
};

/// What the database says of an order of this company, as far as a right depends on it.
pub(crate) struct OrderFact {
    pub(crate) wallet: String,
    pub(crate) amount: Money,
    pub(crate) service: String,
    pub(crate) kind: String,
    /// The type of the movement, whose act the approval names.
    pub(crate) movement_type: Option<String>,
    pub(crate) creator: String,
    /// The seat that the person would fill, the own one or that of an absent person.
    pub(crate) seat: Option<String>,
}

impl OrderFact {
    pub(crate) fn touches(&self) -> Touches<'_> {
        Touches {
            wallet: Some(&self.wallet),
            amount: Some(self.amount),
        }
    }

    /// The name of §10.2 for this action on the service of the order, among those declared.
    pub(crate) fn names(&self, declared: &[&'static str], action: &str) -> Vec<&'static str> {
        let wanted = format!("company.{}.{action}", self.service);
        declared.iter().copied().filter(|n| *n == wanted).collect()
    }
}

/// The order, or `NOT_FOUND` where it is none of this account.
pub(crate) async fn fact(
    tx: &mut Tx<'_>,
    account: &str,
    order: &str,
    person: &str,
    today: &str,
) -> Result<OrderFact, Fault> {
    let params = (account, order, person, today);
    let row = tx.optional::<OrderFacts>(params).await?;
    let text = row.and_then(|row| row.0).ok_or(Fault::not_found())?;
    let value = parsed(&text)?;
    let amount = accept(json!({ "currencyCode": said(&value, "currency"),
        "minorUnits": said(&value, "amount") }))?;
    Ok(OrderFact {
        wallet: said(&value, "wallet").to_owned(),
        amount,
        service: said(&value, "service").to_owned(),
        kind: said(&value, "kind").to_owned(),
        movement_type: value.get("type").and_then(Value::as_str).map(str::to_owned),
        creator: said(&value, "creator").to_owned(),
        seat: value.get("seat").and_then(Value::as_str).map(str::to_owned),
    })
}

/// The confirmation of this content that the person has shown (BUS-020).
fn confirmation(
    admitted: &Admitted<op::DecideApproval>,
    request: &DecideApprovalRequest,
    order: &OrderFact,
) -> Result<String, Fault> {
    let missing = || Fault::General(kit_errors::GeneralError::ApprovalRequired);
    let approved = admitted.evidence().approval().ok_or_else(missing)?;
    let act = match order.kind.as_str() {
        "file" => Some("payment_file"),
        _ => order.movement_type.as_deref(),
    };
    if act != Some(approved.act().as_str()) {
        return Err(missing());
    }
    if approved.content().as_str() != request.content_hash.as_str() {
        return Err(BusinessError::ContentChanged.into());
    }
    Ok(approved.id().to_string())
}

impl BusinessModule {
    /// Asks the right to decide. A substitute holds the right to approve on the account and
    /// counts with the ceiling of the absent person, who holds it for this amount.
    async fn may_decide(
        &self,
        tx: &mut Tx<'_>,
        who: Acting,
        order: &OrderFact,
    ) -> Result<(), Fault> {
        let declared = names_of::<op::DecideApproval>();
        let names = order.names(&declared, "approve");
        let person = who.person.to_string();
        let absent = order.seat.as_deref().filter(|seat| *seat != person);
        let Some(absent) = absent else {
            self.require_in(tx, who, &names, order.touches()).await?;
            return Ok(());
        };
        let account_only = Touches {
            wallet: Some(&order.wallet),
            amount: None,
        };
        self.require_in(tx, who, &names, account_only).await?;
        let absent = kit_ids::PartyId::parse(absent).map_err(|_| Fault::Damaged("seat"))?;
        let other: Member = member_in(
            tx,
            Acting {
                organisation: who.organisation,
                person: absent,
            },
            true,
        )
        .await?;
        if !other.may(&names, true, order.touches()) {
            return Err(BusinessError::RightMissing.into());
        }
        Ok(())
    }

    pub(crate) async fn do_decide_approval(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecideApproval>,
        request: DecideApprovalRequest,
    ) -> Result<DecideApprovalResponse, Halt<BusinessError>> {
        let order = request.order_id.to_string();
        let answer = self
            .decide_order(ctx, admitted, request)
            .await
            .map_err(|fault| crate::fault::halt(fault, &order))?;
        // The vote stands whatever the owner of the content does now; the worker asks again.
        if matches!(
            answer.state,
            BusinessOrderState::Approved | BusinessOrderState::Declined
        ) {
            let _later = self.hand_over(ctx, &order).await;
        }
        Ok(answer)
    }

    async fn decide_order(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::DecideApproval>,
        request: DecideApprovalRequest,
    ) -> Result<DecideApprovalResponse, Fault> {
        let who = acting(admitted)?;
        if request.decision == BusinessDecision::Approve {
            admitted
                .demand(&[Approval::Approve])
                .map_err(Fault::General)?;
        }
        let once = Once::of(admitted, &request)?;
        let ussd = admitted.principal().channel() == Channel::Ussd;
        if ussd {
            self.pin_of_session(admitted, who, &request).await?;
        }
        self.boundaries.step_boundary(Boundary::new(
            "business.DecideApproval",
            "record_vote",
            Moment::BeforeChange,
        ));
        let answer = ctx
            .transaction_boxed(Cause::operation("business.DecideApproval"), |tx| {
                let (once, request) = (&once, &request);
                Box::pin(async move { self.vote_in(tx, admitted, who, once, request).await })
            })
            .await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.DecideApproval",
            "record_vote",
            Moment::AfterChange,
        ));
        Ok(answer)
    }

    async fn vote_in(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::DecideApproval>,
        who: Acting,
        once: &Once,
        request: &DecideApprovalRequest,
    ) -> Result<DecideApprovalResponse, Fault> {
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let member = member_in(tx, who, true).await?;
        let (order, person) = (request.order_id.to_string(), who.person.to_string());
        let today = self.today();
        let found = fact(tx, &member.account, &order, &person, &today).await?;
        self.may_decide(tx, who, &found).await?;
        let approve = request.decision == BusinessDecision::Approve;
        let ussd = admitted.principal().channel() == Channel::Ussd;
        // A plain text page cannot show a file or a salary run (BUS-122).
        if ussd && (found.kind != "payment" || found.service != "payments") {
            return Err(Fault::not_allowed());
        }
        // On USSD a decline, too, carries the PIN for this payment.
        let approval = if approve || ussd {
            Some(confirmation(admitted, request, &found)?)
        } else {
            None
        };
        let version = i32::try_from(request.content_version)
            .map_err(|_| Fault::invalid("content_version"))?;
        let note = request.note_ref.as_ref().map(ToString::to_string);
        let params = (
            &*member.account,
            &*order,
            &*person,
            approve,
            version,
            request.content_hash.as_str(),
            approval.as_deref(),
            note.as_deref(),
            &*today,
            ussd,
        );
        let row = tx.optional::<CastVote>(params).await?;
        let told = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
        match said(&told, "outcome") {
            "OK" => {}
            other => return Err(refused(other)),
        }
        let state = order_state(said(&told, "state"))?;
        if state != BusinessOrderState::Waiting {
            tell_order(tx, &told).await?;
        }
        let approvals = told.get("approvals").and_then(Value::as_u64);
        let approvals = approvals.and_then(|n| u32::try_from(n).ok());
        let answer = DecideApprovalResponse {
            state,
            approvals: approvals.ok_or(Fault::Damaged("approvals"))?,
        };
        once.keep(tx, &answer).await?;
        Ok(answer)
    }

    pub(crate) async fn do_withdraw_order(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::WithdrawOrder>,
        request: WithdrawOrderRequest,
    ) -> Result<WithdrawOrderResponse, Halt<BusinessError>> {
        let order = request.order_id.to_string();
        let answer = self
            .withdraw(ctx, admitted, request)
            .await
            .map_err(|fault| crate::fault::halt(fault, &order))?;
        let _later = self.hand_over(ctx, &order).await;
        Ok(answer)
    }

    async fn withdraw(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::WithdrawOrder>,
        request: WithdrawOrderRequest,
    ) -> Result<WithdrawOrderResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        self.boundaries.step_boundary(Boundary::new(
            "business.WithdrawOrder",
            "withdraw_order",
            Moment::BeforeChange,
        ));
        let order = request.order_id.to_string();
        ctx.transaction_boxed(Cause::operation("business.WithdrawOrder"), |tx| {
            let (once, order) = (&once, &order);
            Box::pin(async move {
                if let Some(answer) = once.first(tx).await? {
                    return Ok(answer);
                }
                let member = member_in(tx, who, true).await?;
                let person = who.person.to_string();
                let found = fact(tx, &member.account, order, &person, &self.today()).await?;
                let names = names_of::<op::WithdrawOrder>();
                self.require_in(tx, who, &names, found.touches()).await?;
                let params = (&*member.account, &**order, &*person);
                let row = tx.optional::<WithdrawTheOrder>(params).await?;
                let told = parsed(&row.ok_or(Fault::Damaged("answer"))?.0)?;
                match said(&told, "outcome") {
                    "OK" => tell_order(tx, &told).await?,
                    other => return Err(refused(other)),
                }
                let answer = WithdrawOrderResponse {
                    state: BusinessOrderState::Withdrawn,
                };
                once.keep(tx, &answer).await?;
                Ok::<_, Fault>(answer)
            })
        })
        .await
    }

    pub(crate) async fn do_add_comment(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::AddComment>,
        request: AddCommentRequest,
    ) -> Result<AddCommentResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::AddComment>();
        let member = self.require_in(tx, who, &names, Touches::default()).await?;
        let (order, person) = (request.order_id.to_string(), who.person.to_string());
        let found = fact(tx, &member.account, &order, &person, &self.today()).await?;
        // Only who sees the order speaks on it: its creator, who can decide, who may view it.
        let views = found.names(&["company.payments.view"], "view");
        let sees = found.creator == person
            || found.seat.is_some()
            || (!views.is_empty() && member.may(&views, false, found.touches()));
        if !sees {
            return Err(Fault::not_found());
        }
        let comment = request.comment_ref.to_string();
        let urgent = request.urgent == Some(true);
        let params = (&*member.account, &*order, &*person, &*comment, urgent);
        let count = tx.optional::<Comment>(params).await?;
        let count = match count.map(|row| row.0) {
            Some(-2) => return Err(Fault::not_found()),
            Some(-3) => return Err(BusinessError::RightMissing.into()),
            Some(n) => u32::try_from(n).map_err(|_| Fault::invalid("order_id"))?,
            None => return Err(Fault::Damaged("answer")),
        };
        let answer = AddCommentResponse { comments: count };
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.AddComment",
            "add_comment",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }
}
