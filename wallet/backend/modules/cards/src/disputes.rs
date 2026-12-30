// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Disputes of the holder (`CRD-070`, `CRD-071`). The result comes from the processor only.

use kit_contract::{Admitted, Declared};
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_ids::HoldId;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::authorise::Authorisation;
use crate::life::own;
use crate::module::{CardModule, clean, person, transaction};
use crate::ports::Said;
use crate::queries::{DisputedPayment, DisputesOf, InsertDispute, ReadDispute, UpdateDispute};
use crate::reversal::uuid;
use crate::store::{Fault, Once, Row, Stored, lock, message, not_found, refused};
use crate::{
    AddDisputeEvidenceRequest, AddDisputeEvidenceResponse, CardError, CardEvent,
    RaiseDisputeRequest, RaiseDisputeResponse, WithdrawDisputeRequest, WithdrawDisputeResponse, op,
};

/// The row of a dispute.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Dispute {
    pub(crate) id: String,
    pub(crate) card_id: String,
    pub(crate) connector: String,
    pub(crate) movement_id: String,
    pub(crate) amount_minor: i64,
    pub(crate) currency: String,
    pub(crate) reason: String,
    pub(crate) answers: Vec<String>,
    pub(crate) evidence: Vec<String>,
    #[serde(rename = "dispute_ref")]
    pub(crate) reference: Option<String>,
    pub(crate) state: String,
    pub(crate) position: i64,
    pub(crate) raised_ms: i64,
    pub(crate) deadline_ms: Option<i64>,
    pub(crate) ended_ms: Option<i64>,
    pub(crate) reminded: bool,
    /// Something is still to be told to the processor.
    pub(crate) unsent: bool,
    pub(crate) credit: String,
    pub(crate) credit_movement: Option<String>,
    pub(crate) back: String,
    pub(crate) chargeback: String,
}

impl Dispute {
    pub(crate) fn is_open(&self) -> bool {
        ["raised", "with_processor", "evidence_needed"].contains(&self.state.as_str())
    }
}

/// The most questions of a reason and the most documents of a dispute.
const MOST_ANSWERS: usize = 6;
const MOST_DOCUMENTS: usize = 10;

pub(crate) async fn read_dispute(tx: &mut Tx<'_>, id: &str) -> Result<Dispute, Fault> {
    let found = tx.optional::<ReadDispute>((id,)).await?;
    let text = found.ok_or_else(not_found)?.0;
    serde_json::from_str(&text).map_err(|_| Fault::Damaged("dispute"))
}

/// The dispute as it is now, under the lock of its card.
pub(crate) async fn locked_dispute(tx: &mut Tx<'_>, id: &str) -> Result<(Row, Dispute), Fault> {
    let card = read_dispute(tx, id).await?.card_id;
    let row = lock(tx, &card).await?;
    Ok((row, read_dispute(tx, id).await?))
}

pub(crate) async fn keep_dispute(tx: &mut Tx<'_>, d: &Dispute) -> Result<(), Fault> {
    let text = serde_json::to_string(d).map_err(|_| Fault::Damaged("dispute"))?;
    tx.run::<UpdateDispute>((&d.id, &text)).await?;
    Ok(())
}

pub(crate) async fn tell_dispute(
    tx: &mut Tx<'_>,
    d: &Dispute,
    kind: fn(Value) -> Result<CardEvent, Fault>,
) -> Result<(), Fault> {
    let event = kind(
        json!({ "requestId": d.id, "movementId": d.movement_id, "state": d.state,
        "amount": { "currencyCode": d.currency, "minorUnits": d.amount_minor.to_string() } }),
    )?;
    kit_events::write(tx, &d.card_id, &event).await?;
    Ok(())
}

pub(crate) fn raised_event(data: Value) -> Result<CardEvent, Fault> {
    Ok(CardEvent::DisputeRaised(message(data)?))
}

pub(crate) fn changed_event(data: Value) -> Result<CardEvent, Fault> {
    Ok(CardEvent::DisputeChanged(message(data)?))
}

/// The dispute of a caller who has its card.
async fn mine<O: Declared>(
    tx: &mut Tx<'_>,
    admitted: &Admitted<O>,
    id: &str,
) -> Result<Dispute, Fault> {
    let (row, d) = locked_dispute(tx, id).await?;
    let party = person(admitted)?.to_string();
    if row.belongs_to(&party) {
        Ok(d)
    } else {
        Err(not_found())
    }
}

fn texts(written: &Value, name: &str) -> Vec<String> {
    let list = written.get(name).and_then(Value::as_array);
    let list = list.into_iter().flatten().filter_map(Value::as_str);
    list.map(str::to_owned).collect()
}

impl CardModule {
    pub(crate) async fn raise(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RaiseDispute>,
        request: RaiseDisputeRequest,
    ) -> Result<RaiseDisputeResponse, Fault> {
        let written = clean(&request)?;
        let once = Once::of(admitted, &written)?;
        person(admitted)?;
        let module = self.clone();
        let answer = transaction(&self.boundaries, ctx, "card.RaiseDispute", move |tx| {
            let (module, once) = (module.clone(), once.clone());
            let (written, card) = (written.clone(), request.card_id);
            let movement = request.movement_id.to_string();
            Box::pin(async move {
                let row = own(tx, admitted, card).await?;
                if let Some(first) = once.answered::<RaiseDisputeResponse>(tx).await? {
                    return Ok(first);
                }
                let id = module.open_dispute(tx, &row, &movement, &written).await?;
                once.answer(tx, message(json!({ "disputeId": id, "state": "raised" }))?)
                    .await
            })
        })
        .await?;
        let _ = self.work_disputes(ctx).await;
        Ok(answer)
    }

    async fn open_dispute(
        &self,
        tx: &mut Tx<'_>,
        row: &Row,
        movement: &str,
        written: &Value,
    ) -> Result<String, Fault> {
        let found = tx.all::<DisputesOf>((&row.id, movement)).await?;
        let open = ["raised", "with_processor", "evidence_needed"];
        if found.iter().any(|d| open.contains(&d.0.as_str())) {
            return Err(refused(CardError::DisputeExists));
        }
        // One that was decided, or gave money, is not opened again.
        if found.iter().any(|d| d.0 != "withdrawn" || d.1 != "none") {
            return Err(refused(CardError::DisputeNotAllowed));
        }
        let paid = tx.optional::<DisputedPayment>((&row.id, movement)).await?;
        let paid = paid.map(|f| Authorisation::read(&f.0)).transpose()?;
        let window = self.settings().dispute_window.as_millis();
        let window = i64::try_from(window).unwrap_or(i64::MAX);
        let now = self.now_ms();
        let paid =
            paid.filter(|a| a.state == "cleared" && now.saturating_sub(a.decided_ms) <= window);
        let paid = paid.ok_or_else(|| refused(CardError::DisputeNotAllowed))?;
        let (answers, evidence) = (
            texts(written, "answerCodes"),
            texts(written, "evidenceRefs"),
        );
        if answers.len() > MOST_ANSWERS {
            return Err(GeneralError::InvalidRequest {
                field: "answer_codes",
            }
            .into());
        }
        if evidence.len() > MOST_DOCUMENTS {
            return Err(refused(CardError::EvidenceInvalid));
        }
        let reason = written
            .get("reason")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let d = Dispute {
            id: uuid(HoldId::new(&*self.parts.clock, &*self.parts.random).to_bytes()),
            card_id: row.id.clone(),
            connector: paid.connector,
            movement_id: movement.to_owned(),
            amount_minor: paid.cleared_minor.max(paid.billing_minor),
            currency: paid.currency,
            reason: reason.to_owned(),
            answers,
            evidence,
            reference: None,
            state: "raised".to_owned(),
            position: 0,
            raised_ms: now,
            deadline_ms: None,
            ended_ms: None,
            reminded: false,
            unsent: true,
            credit: "none".to_owned(),
            credit_movement: None,
            back: "none".to_owned(),
            chargeback: "none".to_owned(),
        };
        let text = serde_json::to_string(&d).map_err(|_| Fault::Damaged("dispute"))?;
        tx.run::<InsertDispute>((&text,)).await?;
        tell_dispute(tx, &d, raised_event).await?;
        Ok(d.id)
    }

    pub(crate) async fn add_evidence_to(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AddDisputeEvidence>,
        request: AddDisputeEvidenceRequest,
    ) -> Result<AddDisputeEvidenceResponse, Fault> {
        let written = clean(&request)?;
        let once = Once::of(admitted, &written)?;
        let added = texts(&written, "evidenceRefs");
        let id = request.dispute_id.to_string();
        let (first, key) = (once.clone(), id.clone());
        let found = transaction(
            &self.boundaries,
            ctx,
            "card.AddDisputeEvidence",
            move |tx| {
                let (once, id) = (first.clone(), key.clone());
                Box::pin(async move {
                    let d = mine(tx, admitted, &id).await?;
                    let stored = once.stored::<AddDisputeEvidenceResponse>(tx).await?;
                    if let Stored::Answered(answer) = stored {
                        return Ok(Err(*answer));
                    }
                    if !d.is_open() {
                        return Err(refused(CardError::DisputeNotAllowed));
                    }
                    once.pending(tx, &d.id).await?;
                    Ok(Ok(d))
                })
            },
        )
        .await?;
        let d = match found {
            Ok(d) => d,
            Err(first) => return Ok(first),
        };
        if added.is_empty() || d.evidence.len().saturating_add(added.len()) > MOST_DOCUMENTS {
            return Err(refused(CardError::EvidenceInvalid));
        }
        if let Some(reference) = &d.reference {
            match self.parts.processor.add_evidence(reference, &added).await {
                Said::Done(()) => {}
                Said::Refused => return Err(refused(CardError::EvidenceInvalid)),
                Said::Unconfirmed => return Err(refused(CardError::ProcessorUnavailable)),
            }
        }
        transaction(
            &self.boundaries,
            ctx,
            "card.AddDisputeEvidence",
            move |tx| {
                let (once, id, added) = (once.clone(), id.clone(), added.clone());
                Box::pin(async move {
                    let (_, mut d) = locked_dispute(tx, &id).await?;
                    if d.is_open() {
                        // A document that is there already is not added again.
                        for document in added {
                            if !d.evidence.contains(&document) {
                                d.evidence.push(document);
                            }
                        }
                        if d.state == "evidence_needed" {
                            "with_processor".clone_into(&mut d.state);
                            tell_dispute(tx, &d, changed_event).await?;
                        }
                        keep_dispute(tx, &d).await?;
                    }
                    let answer = message(json!({ "state": d.state }))?;
                    once.finalise(tx, answer).await
                })
            },
        )
        .await
    }

    pub(crate) async fn withdraw(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::WithdrawDispute>,
        request: WithdrawDisputeRequest,
    ) -> Result<WithdrawDisputeResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        let (id, now) = (request.dispute_id.to_string(), self.now_ms());
        let answer = transaction(&self.boundaries, ctx, "card.WithdrawDispute", move |tx| {
            let (once, id) = (once.clone(), id.clone());
            Box::pin(async move {
                let mut d = mine(tx, admitted, &id).await?;
                if let Some(first) = once.answered::<WithdrawDisputeResponse>(tx).await? {
                    return Ok(first);
                }
                if !["raised", "with_processor"].contains(&d.state.as_str()) {
                    return Err(refused(CardError::DisputeNotAllowed));
                }
                "withdrawn".clone_into(&mut d.state);
                d.ended_ms = Some(now);
                d.unsent = d.reference.is_some();
                keep_dispute(tx, &d).await?;
                tell_dispute(tx, &d, changed_event).await?;
                once.answer(tx, message(json!({ "state": d.state }))?).await
            })
        })
        .await?;
        let _ = self.work_disputes(ctx).await;
        Ok(answer)
    }
}
