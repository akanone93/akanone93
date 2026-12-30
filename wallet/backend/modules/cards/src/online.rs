// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Online payments that the holder confirms (`CRD-060` to `CRD-063`). The first final answer
//! wins; a late yes is never sent.

use kit_contract::{Admitted, Approval};
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{HoldId, Instant, PartyId};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::module::{CardModule, clean, connector, person, transaction};
use crate::policy::{settle, switched};
use crate::ports::{OnlineOrder, Said, Settings};
use crate::queries::{FindOnline, InsertOnline, OpenOnline, ReadOnline, SaveOnline};
use crate::reversal::{amount_of, uuid};
use crate::store::{
    Fault, Once, Row, Stored, by_reference, controls, lock, message, moment, not_found, refused,
    save, tell,
};
use crate::{
    AnswerOnlineApprovalRequest, AnswerOnlineApprovalResponse, CardError, CardEvent,
    HandleOnlineApprovalRequestRequest, HandleOnlineApprovalRequestResponse, op,
};

/// The row of an online approval.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Online {
    id: String,
    card_id: String,
    connector: String,
    approval_ref: String,
    amount_minor: i64,
    currency: String,
    merchant_ref: String,
    statement: String,
    expires_ms: i64,
    answered_ms: Option<i64>,
    state: String,
    fallback: Option<String>,
    sent: bool,
}

impl Online {
    fn read(text: &str) -> Result<Self, Fault> {
        serde_json::from_str(text).map_err(|_| Fault::Damaged("approval"))
    }
}

/// The method that stands in for the app, if one is allowed (`CRD-063`).
fn fallback(settings: &Settings) -> Option<String> {
    let method = settings.online_fallback.as_str();
    let allowed =
        method == "device_of_processor" || (method == "sms_code" && settings.sms_permitted);
    allowed.then(|| method.to_owned())
}

async fn write(tx: &mut Tx<'_>, o: &Online) -> Result<(), Fault> {
    tx.run::<SaveOnline>((&o.id, &o.state, o.answered_ms, o.sent))
        .await?;
    Ok(())
}

/// The approval as it is now, under the lock of its card.
async fn locked(tx: &mut Tx<'_>, id: &str) -> Result<(Row, Online), Fault> {
    let found = tx.optional::<ReadOnline>((id,)).await?;
    let card = Online::read(&found.ok_or_else(not_found)?.0)?.card_id;
    let row = lock(tx, &card).await?;
    let found = tx.optional::<ReadOnline>((id,)).await?;
    Ok((row, Online::read(&found.ok_or_else(not_found)?.0)?))
}

/// What an answer of the holder leads to.
enum Answered {
    Over(AnswerOnlineApprovalResponse),
    /// Expired or answered; what was found out is stored.
    Closed,
    /// Approved: to be sent through `movement`.
    Send(String),
}

impl CardModule {
    pub(crate) async fn online_request(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::HandleOnlineApprovalRequest>,
        request: HandleOnlineApprovalRequestRequest,
    ) -> Result<HandleOnlineApprovalRequestResponse, Fault> {
        let written = clean(&request)?;
        let once = Once::of(admitted, &written)?;
        let (module, processor) = (self.clone(), connector(admitted));
        // A processor signs anew; the statement is not part of the content.
        let mut content = written;
        if let Value::Object(fields) = &mut content {
            fields.remove("statement");
        }
        let content = content.to_string();
        let found = {
            let (processor, card) = (processor.clone(), request.card_ref.as_str().to_owned());
            transaction(
                &self.boundaries,
                ctx,
                "card.HandleOnlineApprovalRequest",
                move |tx| {
                    let (processor, card) = (processor.clone(), card.clone());
                    Box::pin(async move {
                        let id = by_reference(tx, &processor, &card).await?;
                        Ok(lock(tx, &id).await?.holder)
                    })
                },
            )
            .await?
        };
        let holder = PartyId::parse(&found).map_err(|_| Fault::Damaged("holder"))?;
        let app = self.parts.parties.has_app(holder).await;
        let (answer, handed) = transaction(
            &self.boundaries,
            ctx,
            "card.HandleOnlineApprovalRequest",
            move |tx| {
                let (module, once, processor) = (module.clone(), once.clone(), processor.clone());
                let (request, content) = (request.clone(), content.clone());
                Box::pin(async move {
                    type A = HandleOnlineApprovalRequestResponse;
                    if let Some(first) = once.answered::<A>(tx).await? {
                        return Ok((first, None));
                    }
                    let handed = module
                        .open_online(tx, &processor, &request, &content, app)
                        .await?;
                    let answer: A = once
                        .answer(tx, message(json!({ "accepted": true }))?)
                        .await?;
                    Ok((answer, handed))
                })
            },
        )
        .await?;
        if let Some(o) = handed {
            self.hand_over(ctx, o).await?;
        }
        let _ = self.send_online(ctx).await;
        Ok(answer)
    }

    /// Records the request and asks the holder, or closes it at once.
    async fn open_online(
        &self,
        tx: &mut Tx<'_>,
        processor: &str,
        request: &HandleOnlineApprovalRequestRequest,
        content: &str,
        app: bool,
    ) -> Result<Option<Online>, Fault> {
        let id = by_reference(tx, processor, request.card_ref.as_str()).await?;
        let row = lock(tx, &id).await?;
        let reference = request.approval_ref.as_str();
        let found = tx
            .optional::<FindOnline>((processor, reference, content))
            .await?;
        if let Some((_, same)) = found {
            if same {
                return Ok(None);
            }
            self.parts.alerts.raise("card.approvalChanged", &row.id);
            return Err(GeneralError::InvalidRequest {
                field: "approval_ref",
            }
            .into());
        }
        if request.amount.minor_units() <= 0 {
            return Err(GeneralError::InvalidRequest { field: "amount" }.into());
        }
        let now = self.now_ms();
        let settings = self.settings();
        let lifetime = settings.online_approval_lifetime.as_millis();
        let longest = now.saturating_add(i64::try_from(lifetime).unwrap_or(0));
        let asked = Instant::parse(&request.expires_at.to_string());
        let asked = asked.map_err(|_| GeneralError::InvalidRequest {
            field: "expires_at",
        })?;
        let mut control = controls(tx, &row.id).await?;
        settle(&mut control, now);
        let shop = request.merchant.merchant_ref.as_str();
        let allowed = row.state == "active"
            && switched(&control, 0)
            && !control.merchants.iter().any(|m| m == shop)
            && asked.unix_millis() > now;
        let method = fallback(&settings).filter(|_| allowed && !app);
        let waits = allowed && (app || method.is_some());
        let o = Online {
            id: uuid(HoldId::new(&*self.parts.clock, &*self.parts.random).to_bytes()),
            card_id: row.id.clone(),
            connector: processor.to_owned(),
            approval_ref: reference.to_owned(),
            amount_minor: request.amount.minor_units(),
            currency: request.amount.currency().code().to_owned(),
            merchant_ref: shop.to_owned(),
            statement: request.statement.as_str().to_owned(),
            expires_ms: asked.unix_millis().min(longest),
            answered_ms: None,
            state: if waits { "waiting" } else { "declined" }.to_owned(),
            fallback: method,
            sent: false,
        };
        let text = serde_json::to_string(&o).map_err(|_| Fault::Damaged("approval"))?;
        tx.run::<InsertOnline>((&text, content)).await?;
        if waits && o.fallback.is_none() {
            let amount = json!({ "currencyCode": o.currency,
                "minorUnits": o.amount_minor.to_string() });
            let data = json!({ "approvalId": o.id, "cardId": row.id, "amount": amount,
                "deadline": moment(o.expires_ms)? });
            tell(tx, &row.id, CardEvent::OnlineApprovalRequested, data).await?;
        }
        Ok(o.fallback.is_some().then_some(o))
    }

    /// Gives an approval to the method of the processor; where that fails, it is declined.
    async fn hand_over(&self, ctx: &mut Context, o: Online) -> Result<(), Fault> {
        let method = o.fallback.clone().unwrap_or_default();
        let processor = &self.parts.processor;
        if processor.fall_back(&o.approval_ref, &method).await == Said::Done(()) {
            return Ok(());
        }
        self.close_online(ctx, &o.id, "declined", false).await
    }

    /// Ends a waiting approval, or notes that its end has reached the processor.
    async fn close_online(
        &self,
        ctx: &mut Context,
        id: &str,
        state: &'static str,
        sent: bool,
    ) -> Result<(), Fault> {
        let (id, now) = (id.to_owned(), self.now_ms());
        transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let id = id.clone();
            Box::pin(async move {
                let (_, mut o) = locked(tx, &id).await?;
                if o.state == "waiting" {
                    state.clone_into(&mut o.state);
                    o.answered_ms = Some(now);
                }
                o.sent |= sent;
                write(tx, &o).await
            })
        })
        .await
    }

    pub(crate) async fn answer_online(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerOnlineApproval>,
        request: AnswerOnlineApprovalRequest,
    ) -> Result<AnswerOnlineApprovalResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        let party = person(admitted)?.to_string();
        if request.decision.code() == "approve" {
            admitted.demand(&[Approval::Approve])?;
        }
        let (module, first) = (self.clone(), once.clone());
        let answered = transaction(
            &self.boundaries,
            ctx,
            "card.AnswerOnlineApproval",
            move |tx| {
                let (module, once) = (module.clone(), first.clone());
                let (request, party) = (request.clone(), party.clone());
                Box::pin(async move { module.take_answer(tx, &once, &party, &request).await })
            },
        )
        .await?;
        let id = match answered {
            Answered::Over(answer) => {
                let _ = self.send_online(ctx).await;
                return Ok(answer);
            }
            Answered::Closed => {
                let _ = self.send_online(ctx).await;
                return Err(refused(CardError::ApprovalClosed));
            }
            Answered::Send(id) => id,
        };
        self.send_approval(ctx, &id).await?;
        let answer: AnswerOnlineApprovalResponse = message(json!({ "state": "approved" }))?;
        transaction(
            &self.boundaries,
            ctx,
            "card.AnswerOnlineApproval",
            move |tx| {
                let (once, answer) = (once.clone(), answer.clone());
                Box::pin(async move { once.finalise(tx, answer).await })
            },
        )
        .await
    }

    async fn take_answer(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        party: &str,
        request: &AnswerOnlineApprovalRequest,
    ) -> Result<Answered, Fault> {
        let stored = once.stored::<AnswerOnlineApprovalResponse>(tx).await?;
        match stored {
            Stored::Answered(first) => return Ok(Answered::Over(*first)),
            Stored::Pending(id) => return Ok(Answered::Send(id)),
            Stored::New => {}
        }
        let (mut row, mut o) = locked(tx, &request.approval_id.to_string()).await?;
        if row.holder != party {
            return Err(not_found());
        }
        let now = self.now_ms();
        if o.state != "waiting" || o.fallback.is_some() {
            return Ok(Answered::Closed);
        }
        if now >= o.expires_ms {
            "expired".clone_into(&mut o.state);
            o.answered_ms = Some(now);
            write(tx, &o).await?;
            return Ok(Answered::Closed);
        }
        let decision = request.decision.code();
        o.answered_ms = Some(now);
        if decision == "approve" {
            // What is approved is what was shown: amount, currency and shop.
            let amount = request
                .amount
                .map(|m| (m.minor_units(), m.currency().code()));
            let shop = request
                .merchant_ref
                .as_ref()
                .map(kit_contract::Token::as_str);
            if amount != Some((o.amount_minor, o.currency.as_str()))
                || shop != Some(o.merchant_ref.as_str())
            {
                return Err(GeneralError::InvalidRequest { field: "amount" }.into());
            }
            if row.state != "active" {
                return Err(refused(CardError::CardState));
            }
            "approved".clone_into(&mut o.state);
            write(tx, &o).await?;
            once.pending(tx, &o.id).await?;
            return Ok(Answered::Send(o.id));
        }
        let state = if decision == "not_me" {
            "not_me"
        } else {
            "declined"
        };
        state.clone_into(&mut o.state);
        write(tx, &o).await?;
        if state == "not_me" {
            if row.state == "active" {
                "frozen".clone_into(&mut row.state);
                row.frozen_by = Some(party.to_owned());
                row.state_unsent = true;
                row = save(tx, &row).await?;
                let data = json!({ "cardId": row.id, "reason": "not_me" });
                tell(tx, &row.id, CardEvent::Frozen, data).await?;
            }
            let data = json!({ "cardId": row.id, "approvalId": o.id });
            tell(tx, &row.id, CardEvent::FraudSuspected, data).await?;
        }
        let answer = message(json!({ "state": state }))?;
        Ok(Answered::Over(once.answer(tx, answer).await?))
    }

    /// Sends an approval through the gate. A refusal there declines; silence stays due until
    /// the approval expires.
    async fn send_approval(&self, ctx: &mut Context, id: &str) -> Result<(), Fault> {
        let wanted = id.to_owned();
        let (row, o) = transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let id = wanted.clone();
            Box::pin(async move { locked(tx, &id).await })
        })
        .await?;
        if o.sent || self.now_ms() >= o.expires_ms {
            return Err(refused(CardError::ApprovalClosed));
        }
        let order = OnlineOrder {
            key: o.id.clone(),
            card: row.card_id()?,
            holder: PartyId::parse(&row.holder).map_err(|_| Fault::Damaged("holder"))?,
            approval_ref: o.approval_ref.clone(),
            amount: amount_of(&o.currency, o.amount_minor)?,
            merchant_ref: o.merchant_ref.clone(),
            statement: o.statement.clone(),
        };
        match self.parts.money.approve_online(&order).await {
            Said::Done(()) => self.close_online(ctx, id, "approved", true).await,
            Said::Refused => {
                let processor = &self.parts.processor;
                let boundary = Boundary::new("cards.SendApproval", "send", Moment::BeforeSending);
                self.boundaries.step_boundary(boundary);
                let declined = processor.decline_online(&o.approval_ref).await == Said::Done(());
                self.parts.alerts.raise("card.approvalRefused", &row.id);
                self.close_online(ctx, id, "approved", declined).await?;
                Err(refused(CardError::ProcessorUnavailable))
            }
            Said::Unconfirmed => Err(refused(CardError::ProcessorUnavailable)),
        }
    }

    /// Ends the approvals whose time has passed and sends what the processor has not yet got
    /// (`CRD-061`).
    pub(crate) async fn send_online(&self, ctx: &mut Context) -> Result<(), Fault> {
        let now = self.now_ms();
        let found = transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            Box::pin(async move { Ok(tx.all::<OpenOnline>((now,)).await?) })
        })
        .await?;
        for (text,) in found {
            let o = Online::read(&text)?;
            if o.state == "approved" && now < o.expires_ms {
                // One that is refused or silent stays for a later run.
                let _ = self.send_approval(ctx, &o.id).await;
                continue;
            }
            // Where the processor has taken the approval over, it decides alone.
            let boundary = Boundary::new("cards.SendOnline", "send", Moment::BeforeSending);
            self.boundaries.step_boundary(boundary);
            let declined = o.fallback.is_some() && o.state != "declined"
                || self.parts.processor.decline_online(&o.approval_ref).await == Said::Done(());
            if o.state == "waiting" || declined {
                self.close_online(ctx, &o.id, "expired", declined).await?;
            }
        }
        Ok(())
    }
}
