// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Activation, freeze, loss and the other changes of the state of a card (`CRD-020` to
//! `CRD-028`).

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_ids::CardId;
use serde_json::json;

use crate::module::{CardModule, clean, is_staff, person, transaction};
use crate::ports::{Proof, Said};
use crate::request::end;
use crate::store::{
    Fault, Once, Row, lock, lock_with_replaced, message, not_found, refused, save, tell,
};
use crate::{
    ActivateRequest, ActivateResponse, BlockRequest, BlockResponse, CardError, CardEvent,
    FreezeRequest, FreezeResponse, ReleaseActivationRequest, ReleaseActivationResponse,
    UnblockRequest, UnblockResponse, UnfreezeRequest, UnfreezeResponse, op,
};

/// The locked card, only for somebody who may see it: for everybody else it does not exist.
pub(crate) async fn own<O: Declared>(
    tx: &mut Tx<'_>,
    admitted: &Admitted<O>,
    id: CardId,
) -> Result<Row, Fault> {
    let row = lock(tx, &id.to_string()).await?;
    let principal = admitted.principal();
    let visible = is_staff(admitted)
        || principal.calling_module().is_some()
        || principal
            .party()
            .is_some_and(|party| row.belongs_to(&party.to_string()));
    if visible { Ok(row) } else { Err(not_found()) }
}

pub(crate) fn lost_or_stolen(reason: Option<&str>) -> bool {
    matches!(reason, Some("lost" | "stolen"))
}

/// A change that the current state does not allow.
pub(crate) fn require(row: &Row, states: &[&str]) -> Result<(), Fault> {
    if states.contains(&row.state.as_str()) {
        Ok(())
    } else {
        Err(refused(CardError::CardState))
    }
}

/// Where activation stands after the first transaction.
enum Activation {
    Over(Box<ActivateResponse>),
    Wrong(u32),
    Ask(Box<Row>, Proof),
}

impl CardModule {
    /// Tells the processor the state of a card until it has confirmed it (`CRD-023`).
    pub(crate) async fn push_state(&self, ctx: &mut Context, id: &str) -> Result<(), Fault> {
        let row = self.card_now(ctx, id).await?;
        let Some(card_ref) = row.processor_ref.as_deref().filter(|_| row.state_unsent) else {
            return Ok(());
        };
        let reason = row.block_reason.as_deref();
        let (state, reason) = match row.state.as_str() {
            "active" => ("active", "customer"),
            "frozen" => ("frozen", "customer"),
            "blocked" => ("blocked", reason.unwrap_or("risk")),
            "cancelled" | "replaced" | "expired" => (
                "cancelled",
                reason
                    .filter(|r| lost_or_stolen(Some(r)))
                    .unwrap_or("customer"),
            ),
            _ => return Ok(()),
        };
        let processor = &self.parts.processor;
        if processor.set_state(card_ref, state, reason).await != Said::Done(()) {
            return Ok(());
        }
        let (id, version) = (id.to_owned(), row.version);
        transaction(ctx, "card.Sweep", move |tx| {
            let id = id.clone();
            Box::pin(async move {
                let mut row = lock(tx, &id).await?;
                if row.version == version {
                    row.state_unsent = false;
                    save(tx, &row).await?;
                }
                Ok(())
            })
        })
        .await
    }

    /// The old card of a replacement ends when the new one works (`CRD-026`).
    pub(crate) async fn retire_replaced(
        &self,
        tx: &mut Tx<'_>,
        new: &Row,
        now: i64,
    ) -> Result<(), Fault> {
        let Some(old) = &new.replaces_id else {
            return Ok(());
        };
        let mut old = lock(tx, old).await?;
        if !["active", "frozen", "blocked"].contains(&old.state.as_str()) {
            return Ok(());
        }
        old.replaced_by_id = Some(new.id.clone());
        end(tx, &mut old, "replaced", "renewed", now).await?;
        let data = json!({ "cardId": old.id, "newCardId": new.id, "reason": "replaced" });
        tell(tx, &old.id, CardEvent::Replaced, data).await
    }

    pub(crate) async fn activate_card(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Activate>,
        request: ActivateRequest,
    ) -> Result<ActivateResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        let holder = person(admitted)?.to_string();
        let settings = self.settings();
        let attempts = settings.activation_attempts;
        let step = {
            let (once, holder) = (once.clone(), holder.clone());
            transaction(ctx, "card.Activate", move |tx| {
                let (once, holder, request) = (once.clone(), holder.clone(), request.clone());
                Box::pin(
                    async move { begin_activation(tx, &once, &holder, request, attempts).await },
                )
            })
            .await?
        };
        let (row, proof) = match step {
            Activation::Over(first) => return Ok(*first),
            Activation::Wrong(0) => return Err(refused(CardError::ActivationLocked)),
            Activation::Wrong(left) => {
                let attempts_left = left;
                return Err(refused(CardError::ActivationFailed { attempts_left }));
            }
            Activation::Ask(row, proof) => (row, proof),
        };
        let card_ref = row.processor_ref.as_deref().ok_or(Fault::Damaged("card"))?;
        let said = self.parts.processor.activate(card_ref, &proof).await;
        let left = attempts.saturating_sub(row.activation_failures);
        match said {
            Said::Done(()) => {}
            Said::Refused if left == 0 => return Err(refused(CardError::ActivationLocked)),
            Said::Refused => {
                let once = once.clone();
                transaction(ctx, "card.Activate", move |tx| {
                    let once = once.clone();
                    Box::pin(async move { once.keep(tx, Some(&format!("!{left}"))).await })
                })
                .await?;
                let attempts_left = left;
                return Err(refused(CardError::ActivationFailed { attempts_left }));
            }
            Said::Unconfirmed => return Err(refused(CardError::ProcessorUnavailable)),
        }
        let (module, id, now) = (self.clone(), row.id.clone(), self.now_ms());
        let answer = transaction(ctx, "card.Activate", move |tx| {
            let (module, once, id) = (module.clone(), once.clone(), id.clone());
            Box::pin(async move { module.finish_activation(tx, &once, &id, now).await })
        })
        .await?;
        let Some(answer) = answer else {
            self.push_state(ctx, &row.id).await?;
            return Err(refused(CardError::CardState));
        };
        if let Some(old) = &row.replaces_id {
            self.push_state(ctx, old).await?;
        }
        Ok(answer)
    }

    async fn finish_activation(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        id: &str,
        now: i64,
    ) -> Result<Option<ActivateResponse>, Fault> {
        // The key may be marked as taken by the first transaction of this very call.
        let mut row = lock_with_replaced(tx, id).await?;
        if row.state != "sent" {
            // The card ended while the processor activated it: it is told the truth again.
            row.state_unsent = true;
            save(tx, &row).await?;
            return Ok(None);
        }
        "active".clone_into(&mut row.state);
        row.activation_failures = 0;
        row.activated_ms = Some(now);
        let row = save(tx, &row).await?;
        tell(
            tx,
            &row.id,
            CardEvent::Activated,
            json!({ "cardId": row.id }),
        )
        .await?;
        self.retire_replaced(tx, &row, now).await?;
        let answer: ActivateResponse = message(json!({ "card": row.view()? }))?;
        once.keep(tx, Some(&answer.write().to_string())).await?;
        Ok(Some(answer))
    }

    pub(crate) async fn freeze_card(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Freeze>,
        request: FreezeRequest,
    ) -> Result<FreezeResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        let id = request.card_id.to_string();
        let answer = transaction(ctx, "card.Freeze", move |tx| {
            let (once, admitted, request) = (once.clone(), admitted, request.clone());
            Box::pin(async move {
                if let Some(first) = once.answered::<FreezeResponse>(tx).await? {
                    return Ok(first);
                }
                let mut row = own(tx, admitted, request.card_id).await?;
                row.unchanged(request.etag.as_ref().map(kit_contract::Code::as_str))?;
                require(&row, &["active"])?;
                // A module freezes for the person who decides about the card.
                let by = admitted.principal().party().map(|party| party.to_string());
                let decides = row.controller.clone().unwrap_or_else(|| row.holder.clone());
                row.frozen_by = Some(by.unwrap_or(decides));
                "frozen".clone_into(&mut row.state);
                row.state_unsent = true;
                let row = save(tx, &row).await?;
                let data = json!({ "cardId": row.id, "reason": "holder" });
                tell(tx, &row.id, CardEvent::Frozen, data).await?;
                once.answer(tx, message(json!({ "card": row.view()? }))?)
                    .await
            })
        })
        .await?;
        // The freeze counts from here, whatever the processor says.
        self.push_state(ctx, &id).await?;
        Ok(answer)
    }

    pub(crate) async fn unfreeze_card(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Unfreeze>,
        request: UnfreezeRequest,
    ) -> Result<UnfreezeResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        let signed_in = person(admitted)?;
        let party = signed_in.to_string();
        // A controller lifts a freeze only while being the guardian (CRD-018).
        let card = self.card_now(ctx, &request.card_id.to_string()).await?;
        if card.controller.as_ref() == Some(&party) && !self.guards(&card, signed_in).await? {
            return Err(refused(CardError::GuardianOnly));
        }
        let step = {
            let (once, request) = (once.clone(), request.clone());
            transaction(ctx, "card.Unfreeze", move |tx| {
                let (once, admitted) = (once.clone(), admitted);
                let (request, party) = (request.clone(), party.clone());
                Box::pin(async move {
                    if let Some(first) = once.answered::<UnfreezeResponse>(tx).await? {
                        return Ok(Err(Box::new(first)));
                    }
                    let row = own(tx, admitted, request.card_id).await?;
                    row.unchanged(request.etag.as_ref().map(kit_contract::Code::as_str))?;
                    if row.state == "blocked" || lost_or_stolen(row.block_reason.as_deref()) {
                        return Err(refused(CardError::CardBlocked));
                    }
                    require(&row, &["frozen"])?;
                    let froze = row.frozen_by.as_deref() == Some(party.as_str());
                    if !froze && row.controller.as_deref() != Some(party.as_str()) {
                        return Err(GeneralError::NotAllowed.into());
                    }
                    Ok(Ok(row))
                })
            })
            .await?
        };
        let row = match step {
            Ok(row) => row,
            Err(first) => return Ok(*first),
        };
        self.lift(ctx, once, row, "card.Unfreeze").await
    }

    /// Lets a card work again once the processor has confirmed it, and only if nothing has
    /// happened to the card meanwhile.
    async fn lift<A: Wire + Clone + Send + 'static>(
        &self,
        ctx: &mut Context,
        once: Once,
        row: Row,
        operation: &'static str,
    ) -> Result<A, Fault> {
        let card_ref = row.processor_ref.as_deref().ok_or(Fault::Damaged("card"))?;
        let said = self
            .parts
            .processor
            .set_state(card_ref, "active", "customer")
            .await;
        if said != Said::Done(()) {
            // For a card that the processor decides about, a lost answer may have lifted it:
            // the processor is told the truth until it confirms.
            if said == Said::Unconfirmed && row.kind != "wallet" {
                self.tell_again(ctx, &row.id).await?;
            }
            return Err(refused(CardError::ProcessorUnavailable));
        }
        let (id, keep) = (row.id.clone(), once.clone());
        let version = row.version;
        let lifted = transaction(ctx, operation, move |tx| {
            let (once, id) = (keep.clone(), id.clone());
            Box::pin(async move { lift_locked::<A>(tx, &once, &id, version).await })
        })
        .await?;
        if let Some(answer) = lifted {
            return Ok(answer);
        }
        self.tell_again(ctx, &row.id).await?;
        Err(GeneralError::ChangedMeanwhile.into())
    }

    /// Marks the state of a card as not yet confirmed and tells the processor.
    async fn tell_again(&self, ctx: &mut Context, id: &str) -> Result<(), Fault> {
        let card = id.to_owned();
        transaction(ctx, "card.Sweep", move |tx| {
            let card = card.clone();
            Box::pin(async move {
                let mut row = lock(tx, &card).await?;
                row.state_unsent = true;
                save(tx, &row).await?;
                Ok(())
            })
        })
        .await?;
        self.push_state(ctx, id).await
    }

    pub(crate) async fn unblock_card(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Unblock>,
        request: UnblockRequest,
    ) -> Result<UnblockResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        let step = {
            let once = once.clone();
            transaction(ctx, "card.Unblock", move |tx| {
                let (once, request) = (once.clone(), request.clone());
                Box::pin(async move {
                    if let Some(first) = once.answered::<UnblockResponse>(tx).await? {
                        return Ok(Err(Box::new(first)));
                    }
                    let row = lock(tx, &request.card_id.to_string()).await?;
                    row.unchanged(request.etag.as_ref().map(kit_contract::Code::as_str))?;
                    if lost_or_stolen(row.block_reason.as_deref()) {
                        return Err(refused(CardError::CardBlocked));
                    }
                    require(&row, &["blocked"])?;
                    Ok(Ok(row))
                })
            })
            .await?
        };
        let row = match step {
            Ok(row) => row,
            Err(first) => return Ok(*first),
        };
        self.lift(ctx, once, row, "card.Unblock").await
    }

    pub(crate) async fn block_card(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Block>,
        request: BlockRequest,
    ) -> Result<BlockResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        let id = request.card_id.to_string();
        let answer = transaction(ctx, "card.Block", move |tx| {
            let (once, request) = (once.clone(), request.clone());
            Box::pin(async move {
                if let Some(first) = once.answered::<BlockResponse>(tx).await? {
                    return Ok(first);
                }
                let mut row = lock(tx, &request.card_id.to_string()).await?;
                row.unchanged(request.etag.as_ref().map(kit_contract::Code::as_str))?;
                let reason = request.reason.code();
                let worse = row.state == "blocked"
                    && lost_or_stolen(Some(reason))
                    && !lost_or_stolen(row.block_reason.as_deref());
                if !worse {
                    require(&row, &["active", "frozen"])?;
                }
                "blocked".clone_into(&mut row.state);
                row.block_reason = Some(reason.to_owned());
                row.frozen_by = None;
                row.state_unsent = true;
                let row = save(tx, &row).await?;
                tell_blocked(tx, &row, reason).await?;
                once.answer(tx, message(json!({ "card": row.view()? }))?)
                    .await
            })
        })
        .await?;
        self.push_state(ctx, &id).await?;
        Ok(answer)
    }

    pub(crate) async fn release_activation_of(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ReleaseActivation>,
        request: ReleaseActivationRequest,
    ) -> Result<ReleaseActivationResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        if let Some(first) = once.answered(tx).await? {
            return Ok(first);
        }
        let mut row = lock(tx, &request.card_id.to_string()).await?;
        row.unchanged(request.etag.as_ref().map(kit_contract::Code::as_str))?;
        require(&row, &["sent"])?;
        row.activation_failures = 0;
        let row = save(tx, &row).await?;
        once.answer(tx, message(json!({ "card": row.view()? }))?)
            .await
    }
}

/// The change of a lifted freeze or block; `None` if the card has changed meanwhile.
async fn lift_locked<A: Wire>(
    tx: &mut Tx<'_>,
    once: &Once,
    id: &str,
    version: i64,
) -> Result<Option<A>, Fault> {
    if let Some(first) = once.answered::<A>(tx).await? {
        return Ok(Some(first));
    }
    let mut row = lock(tx, id).await?;
    if row.version != version {
        return Ok(None);
    }
    let was_frozen = row.state == "frozen";
    "active".clone_into(&mut row.state);
    row.frozen_by = None;
    row.block_reason = None;
    let row = save(tx, &row).await?;
    if was_frozen {
        let data = json!({ "cardId": row.id, "reason": "holder" });
        tell(tx, &row.id, CardEvent::Unfrozen, data).await?;
    } else {
        tell_blocked(tx, &row, "lifted").await?;
    }
    let answer: A = message(json!({ "card": row.view()? }))?;
    once.answer(tx, answer).await.map(Some)
}

pub(crate) async fn tell_blocked(tx: &mut Tx<'_>, row: &Row, reason: &str) -> Result<(), Fault> {
    let state = format!("CARD_STATE_{}", row.state.to_ascii_uppercase());
    let data = json!({ "cardId": row.id, "reason": reason, "state": state });
    tell(tx, &row.id, CardEvent::Blocked, data).await
}

async fn begin_activation(
    tx: &mut Tx<'_>,
    once: &Once,
    holder: &str,
    request: ActivateRequest,
    attempts: u32,
) -> Result<Activation, Fault> {
    if let Some(first) = once.first(tx).await? {
        if let Some(left) = first.strip_prefix('!') {
            let left = left.parse().map_err(|_| Fault::Damaged("answer"))?;
            return Ok(Activation::Wrong(left));
        }
        let value = serde_json::from_str(&first).map_err(|_| Fault::Damaged("answer"))?;
        return Ok(Activation::Over(Box::new(message(value)?)));
    }
    let mut row = lock(tx, &request.card_id.to_string()).await?;
    if row.holder != holder {
        return Err(not_found());
    }
    row.unchanged(request.etag.as_ref().map(kit_contract::Code::as_str))?;
    require(&row, &["sent"])?;
    if row.activation_failures >= attempts {
        return Err(refused(CardError::ActivationLocked));
    }
    let proof = match (&request.last_four, &request.component_ref) {
        (Some(digits), None) => Proof::LastFour(digits.as_str().to_owned()),
        (None, Some(read)) => Proof::Component(read.as_str().to_owned()),
        _ => return Err(GeneralError::InvalidRequest { field: "last_four" }.into()),
    };
    // Counted before anybody is asked, so that guessing at once or a lost answer gains nothing.
    row.activation_failures = row.activation_failures.saturating_add(1);
    let row = save(tx, &row).await?;
    let wrong =
        matches!(&proof, Proof::LastFour(d) if Some(d.as_str()) != row.last_four.as_deref());
    if wrong {
        let left = attempts.saturating_sub(row.activation_failures);
        once.keep(tx, Some(&format!("!{left}"))).await?;
        return Ok(Activation::Wrong(left));
    }
    once.keep(tx, None).await?;
    Ok(Activation::Ask(Box::new(row), proof))
}
