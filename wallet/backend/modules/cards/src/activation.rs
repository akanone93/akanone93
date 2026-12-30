// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Activation of a physical card and its release after too many failures (`CRD-020`,
//! `CRD-021`).

use kit_contract::{Admitted, Wire};
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use serde_json::json;

use crate::life::require;
use crate::module::{CardModule, clean, person, transaction};
use crate::ports::{Proof, Said};
use crate::store::{
    Fault, Once, Row, lock, lock_with_replaced, message, not_found, refused, save, tell,
};
use crate::{
    ActivateRequest, ActivateResponse, CardError, CardEvent, ReleaseActivationRequest,
    ReleaseActivationResponse, op,
};

/// Where activation stands after the first transaction.
enum Activation {
    Over(Box<ActivateResponse>),
    Wrong(u32),
    Ask(Box<Row>, Proof),
}

impl CardModule {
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
            transaction(&self.boundaries, ctx, "card.Activate", move |tx| {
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
        self.prove(ctx, &once, &row, &proof, attempts).await?;
        let (module, id, now) = (self.clone(), row.id.clone(), self.now_ms());
        let answer = transaction(&self.boundaries, ctx, "card.Activate", move |tx| {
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

    /// Asks the processor whether the card is in the hand.
    async fn prove(
        &self,
        ctx: &mut Context,
        once: &Once,
        row: &Row,
        proof: &Proof,
        attempts: u32,
    ) -> Result<(), Fault> {
        let card_ref = row.processor_ref.as_deref().ok_or(Fault::Damaged("card"))?;
        let left = attempts.saturating_sub(row.activation_failures);
        match self.parts.processor.activate(card_ref, proof).await {
            Said::Done(()) => Ok(()),
            Said::Refused if left == 0 => Err(refused(CardError::ActivationLocked)),
            Said::Refused => {
                let once = once.clone();
                transaction(&self.boundaries, ctx, "card.Activate", move |tx| {
                    let once = once.clone();
                    Box::pin(async move { once.keep(tx, Some(&format!("!{left}"))).await })
                })
                .await?;
                let attempts_left = left;
                Err(refused(CardError::ActivationFailed { attempts_left }))
            }
            Said::Unconfirmed => Err(refused(CardError::ProcessorUnavailable)),
        }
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
