// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Cancelling and replacing a card (`CRD-025` to `CRD-027`).

use kit_contract::{Admitted, Approval};
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_ids::CardId;
use serde_json::json;

use crate::life::{lost_or_stolen, own, tell_blocked};
use crate::module::{CardModule, clean, is_staff, person, transaction};
use crate::queries::{ReplacementOf, SaveCard};
use crate::request::end;
use crate::store::{
    Fault, Once, Row, Stored, controls, insert, lock, message, not_found, read, refused, save,
    save_controls, tell,
};
use crate::{
    CancelRequest, CancelResponse, CardError, CardEvent, ReplaceRequest, ReplaceResponse, op,
};

impl CardModule {
    pub(crate) async fn cancel_card(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Cancel>,
        request: CancelRequest,
    ) -> Result<CancelResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        let (id, now) = (request.card_id.to_string(), self.now_ms());
        let answer = transaction(&self.boundaries, ctx, "card.Cancel", move |tx| {
            let (once, admitted, request) = (once.clone(), admitted, request.clone());
            Box::pin(async move {
                if let Some(first) = once.answered::<CancelResponse>(tx).await? {
                    return Ok(first);
                }
                let mut row = own(tx, admitted, request.card_id).await?;
                row.unchanged(request.etag.as_ref().map(kit_contract::Code::as_str))?;
                if row.is_final() {
                    return Err(refused(CardError::CardState));
                }
                let reason = if is_staff(admitted) {
                    "staff"
                } else {
                    "holder"
                };
                end(tx, &mut row, "cancelled", reason, now).await?;
                once.answer(tx, message(json!({ "card": row.view()? }))?)
                    .await
            })
        })
        .await?;
        self.after_end(ctx, &id).await?;
        Ok(answer)
    }

    /// What follows the end of a card outside the database.
    pub(crate) async fn after_end(&self, ctx: &mut Context, id: &str) -> Result<(), Fault> {
        self.push_state(ctx, id).await?;
        let row = self.card_now(ctx, id).await?;
        if row.fee_state == "releasing" && self.parts.money.release_fee(row.card_id()?).await {
            let id = id.to_owned();
            transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
                let id = id.clone();
                Box::pin(async move {
                    let mut row = lock(tx, &id).await?;
                    "released".clone_into(&mut row.fee_state);
                    save(tx, &row).await?;
                    Ok(())
                })
            })
            .await?;
        }
        Ok(())
    }

    pub(crate) async fn replace_card(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Replace>,
        request: ReplaceRequest,
    ) -> Result<ReplaceResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        let lost = matches!(request.reason.code(), "lost" | "stolen");
        if !lost && !is_staff(admitted) {
            admitted.demand(&[Approval::Approve])?;
        }
        if !lost && !request.new_card {
            return Err(GeneralError::InvalidRequest { field: "new_card" }.into());
        }
        self.check_new_place(ctx, admitted, &request).await?;
        let new_id = CardId::new(&*self.parts.clock, &*self.parts.random).to_string();
        let (module, id) = (self.clone(), request.card_id.to_string());
        let keep = once.clone();
        let stored = transaction(&self.boundaries, ctx, "card.Replace", move |tx| {
            let (module, once) = (module.clone(), keep.clone());
            let (request, new_id) = (request.clone(), new_id.clone());
            Box::pin(async move {
                module
                    .store_replacement(tx, &once, admitted, &request, new_id)
                    .await
            })
        })
        .await?;
        self.after_end(ctx, &id).await?;
        let new = match stored {
            Stored::Answered(first) => return Ok(*first),
            Stored::Pending(new) => new,
            Stored::New => return Err(Fault::Damaged("key")),
        };
        self.advance(ctx, &new).await?;
        // A virtual card works at once, and the old one has then ended.
        self.push_state(ctx, &id).await?;
        transaction(&self.boundaries, ctx, "card.Replace", move |tx| {
            let (once, id, new) = (once.clone(), id.clone(), new.clone());
            Box::pin(async move {
                let old = read(tx, &id).await?;
                let new = read(tx, &new).await?;
                let answer = json!({ "card": old.view()?, "newCard": new.view()? });
                once.finalise(tx, message(answer)?).await
            })
        })
        .await
    }

    /// Another place for the new card needs an approval and is checked as for a first card.
    async fn check_new_place(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Replace>,
        request: &ReplaceRequest,
    ) -> Result<(), Fault> {
        let address = request
            .delivery_address_ref
            .as_ref()
            .map(kit_contract::Token::as_str);
        let branch = request
            .delivery_branch_code
            .as_ref()
            .map(kit_contract::Code::as_str);
        if address.is_none() && branch.is_none() {
            return Ok(());
        }
        let staff = is_staff(admitted);
        let asks = if staff { None } else { Some(person(admitted)?) };
        let row = self.card_now(ctx, &request.card_id.to_string()).await?;
        if asks.is_some_and(|party| !row.belongs_to(&party.to_string())) {
            return Err(not_found());
        }
        if !staff {
            admitted.demand(&[Approval::Approve])?;
        }
        let holder = kit_ids::PartyId::parse(&row.holder).map_err(|_| Fault::Damaged("holder"))?;
        let asks = asks.unwrap_or(holder);
        self.delivery_place(asks, holder, &row.form, address, branch)
            .await
    }

    async fn store_replacement(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        admitted: &Admitted<op::Replace>,
        request: &ReplaceRequest,
        new_id: String,
    ) -> Result<Stored<ReplaceResponse>, Fault> {
        let stored = once.stored(tx).await?;
        if !matches!(stored, Stored::New) {
            return Ok(stored);
        }
        let mut old = own(tx, admitted, request.card_id).await?;
        old.unchanged(request.etag.as_ref().map(kit_contract::Code::as_str))?;
        let reason = request.reason.code();
        let lost = matches!(reason, "lost" | "stolen");
        let working = ["active", "frozen", "blocked"].contains(&old.state.as_str());
        if !(working || lost && ["producing", "sent"].contains(&old.state.as_str())) {
            return Err(refused(CardError::CardState));
        }
        let waiting = tx.optional::<ReplacementOf>((&old.id,)).await?;
        if waiting.is_some() && !lost {
            return Err(refused(CardError::CardState));
        }
        // A child gets no card without the guardian, but a loss blocks at once (CRD-018).
        let child = old.controller.is_some()
            && admitted
                .principal()
                .party()
                .is_some_and(|p| p.to_string() == old.holder);
        if child && !lost {
            return Err(refused(CardError::GuardianOnly));
        }
        if lost {
            old = block_lost(tx, old, reason, working).await?;
        }
        let made = match waiting {
            Some((id,)) => Some(read(tx, &id).await?),
            None if request.new_card && !child => {
                Some(self.replacement(tx, &old, request, new_id).await?)
            }
            None => None,
        };
        if lost {
            retire(tx, &mut old, made.as_ref(), reason, working, self.now_ms()).await?;
        }
        if let Some(new) = made {
            once.pending(tx, &new.id).await?;
            return Ok(Stored::Pending(new.id));
        }
        let answer = message(json!({ "card": old.view()? }))?;
        Ok(Stored::Answered(Box::new(once.answer(tx, answer).await?)))
    }

    /// The new card, approved and with the controls of the old one (`CRD-026`).
    pub(crate) async fn replacement(
        &self,
        tx: &mut Tx<'_>,
        old: &Row,
        request: &ReplaceRequest,
        id: String,
    ) -> Result<Row, Fault> {
        let address = request
            .delivery_address_ref
            .as_ref()
            .map(|a| a.as_str().to_owned());
        let branch = request
            .delivery_branch_code
            .as_ref()
            .map(|b| b.as_str().to_owned());
        let moved = address.is_some() || branch.is_some();
        let mut row = self.successor(old, id);
        if moved {
            row.address_ref = address;
            row.branch_code = branch;
        }
        store_successor(tx, old, row).await
    }

    /// A card like the old one that has not begun.
    pub(crate) fn successor(&self, old: &Row, id: String) -> Row {
        Row {
            id,
            holder: old.holder.clone(),
            controller: old.controller.clone(),
            kind: old.kind.clone(),
            form: old.form.clone(),
            product_code: old.product_code.clone(),
            design_code: old.design_code.clone(),
            name_form: old.name_form.clone(),
            funding_ref: old.funding_ref.clone(),
            currency: old.currency.clone(),
            address_ref: old.address_ref.clone(),
            branch_code: old.branch_code.clone(),
            replaces_id: Some(old.id.clone()),
            state: "requested".to_owned(),
            fee_state: "none".to_owned(),
            created_ms: self.now_ms(),
            ..Row::default()
        }
    }
}

/// A lost card ends: replaced where a new one follows a card that worked, else cancelled.
async fn retire(
    tx: &mut Tx<'_>,
    old: &mut Row,
    made: Option<&Row>,
    reason: &str,
    working: bool,
    now: i64,
) -> Result<(), Fault> {
    old.replaced_by_id = made.map(|new| new.id.clone());
    let state = if made.is_some() && working {
        "replaced"
    } else {
        "cancelled"
    };
    end(tx, old, state, reason, now).await?;
    if state == "replaced" {
        let new = old.replaced_by_id.clone();
        let data = json!({ "cardId": old.id, "newCardId": new, "reason": reason });
        tell(tx, &old.id, CardEvent::Replaced, data).await?;
    }
    Ok(())
}

/// Blocks a card that is lost or stolen; the first such reason stays.
async fn block_lost(
    tx: &mut Tx<'_>,
    mut row: Row,
    reason: &str,
    working: bool,
) -> Result<Row, Fault> {
    if !lost_or_stolen(row.block_reason.as_deref()) {
        row.block_reason = Some(reason.to_owned());
    }
    row.frozen_by = None;
    if working {
        "blocked".clone_into(&mut row.state);
        row.state_unsent = true;
        row = save(tx, &row).await?;
        tell_blocked(tx, &row, reason).await?;
    }
    Ok(row)
}

/// Stores the card that follows an old one, approved. It locks no row: the insert holds the new
/// one, whose ID need not come after that of the old card.
pub(crate) async fn store_successor(
    tx: &mut Tx<'_>,
    old: &Row,
    mut row: Row,
) -> Result<Row, Fault> {
    let carried = controls(tx, &old.id).await?;
    insert(tx, &row).await?;
    save_controls(tx, &row.id, &carried).await?;
    "approved".clone_into(&mut row.state);
    let text = serde_json::to_string(&row).map_err(|_| Fault::Damaged("card"))?;
    tx.run::<SaveCard>((&row.id, &text)).await?;
    read(tx, &row.id).await
}
