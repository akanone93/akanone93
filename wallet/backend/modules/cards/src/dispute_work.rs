// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a dispute still needs (`CRD-071` to `CRD-074`): filing, results, deadlines and the
//! money, each once by its own key.

use kit_contract::Admitted;
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_ids::PartyId;
use serde_json::json;

use crate::disputes::{Dispute, keep_dispute, locked_dispute, tell_dispute};
use crate::module::{CardModule, clean, connector, transaction};
use crate::ports::{BookKind, Booked, Booking, Filing, Said};
use crate::queries::{DisputeByRef, DisputedClearing, DueDisputes};
use crate::reversal::amount_of;
use crate::store::{Fault, Once, Row, message, not_found};
use crate::{HandleDisputeChangeRequest, HandleDisputeChangeResponse, op};

fn millis(time: core::time::Duration) -> i64 {
    i64::try_from(time.as_millis()).unwrap_or(i64::MAX)
}

impl CardModule {
    pub(crate) async fn dispute_change(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::HandleDisputeChange>,
        request: HandleDisputeChangeRequest,
    ) -> Result<HandleDisputeChangeResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        let (module, processor) = (self.clone(), connector(admitted));
        let answer = transaction(
            &self.boundaries,
            ctx,
            "card.HandleDisputeChange",
            move |tx| {
                let (module, once, processor) = (module.clone(), once.clone(), processor.clone());
                let request = request.clone();
                Box::pin(async move {
                    if let Some(first) = once.answered::<HandleDisputeChangeResponse>(tx).await? {
                        return Ok(first);
                    }
                    module.take_result(tx, &processor, &request).await?;
                    once.answer(tx, message(json!({ "accepted": true }))?).await
                })
            },
        )
        .await?;
        let _ = self.work_disputes(ctx).await;
        Ok(answer)
    }

    async fn take_result(
        &self,
        tx: &mut Tx<'_>,
        processor: &str,
        request: &HandleDisputeChangeRequest,
    ) -> Result<(), Fault> {
        let invalid = |field| Fault::General(GeneralError::InvalidRequest { field });
        let position = request.position.as_str().parse::<i64>();
        let position = position.map_err(|_| invalid("position"))?;
        let state = request.state.as_str();
        if !["evidence_needed", "won", "lost"].contains(&state) {
            return Err(invalid("state"));
        }
        let reference = request.dispute_ref.as_str();
        let found = tx.optional::<DisputeByRef>((processor, reference)).await?;
        let (_, mut d) = locked_dispute(tx, &found.ok_or_else(not_found)?.0).await?;
        if position <= d.position {
            return Ok(());
        }
        if !d.is_open() {
            // The first result stands.
            if d.state != state {
                self.parts
                    .alerts
                    .raise("card.disputeResultChanged", &d.card_id);
            }
            return Ok(());
        }
        d.position = position;
        if d.state == "evidence_needed" && state == "won" {
            "with_processor".clone_into(&mut d.state);
            keep_dispute(tx, &d).await?;
        }
        let changed = d.state != state;
        state.clone_into(&mut d.state);
        if state != "evidence_needed" {
            d.ended_ms = Some(self.now_ms());
        }
        keep_dispute(tx, &d).await?;
        if changed {
            tell_dispute(tx, &d, false).await?;
        }
        Ok(())
    }

    /// Does for each dispute what is due; a step without an answer stays due.
    pub(crate) async fn work_disputes(&self, ctx: &mut Context) -> Result<(), Fault> {
        let found = transaction(&self.boundaries, ctx, "card.Sweep", |tx| {
            Box::pin(async move { Ok(tx.all::<DueDisputes>(()).await?) })
        })
        .await?;
        for (id,) in found {
            self.file(ctx, &id).await?;
            self.deadline(ctx, &id).await?;
            self.money_of(ctx, &id).await?;
        }
        Ok(())
    }

    async fn dispute_now(&self, ctx: &mut Context, id: &str) -> Result<(Row, Dispute), Fault> {
        let id = id.to_owned();
        transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let id = id.clone();
            Box::pin(async move { locked_dispute(tx, &id).await })
        })
        .await
    }

    /// Stores what a step has led to, unless the dispute has moved on.
    async fn moved(&self, ctx: &mut Context, was: &Dispute, next: Dispute) -> Result<(), Fault> {
        let (state, id) = (was.state.clone(), was.id.clone());
        let told = next.state != was.state || next.reminded != was.reminded;
        transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let (state, id, next) = (state.clone(), id.clone(), next.clone());
            Box::pin(async move {
                let (_, mut d) = locked_dispute(tx, &id).await?;
                if d.state != state {
                    return Ok(());
                }
                d.state.clone_from(&next.state);
                d.reference.clone_from(&next.reference);
                (d.deadline_ms, d.ended_ms) = (next.deadline_ms, next.ended_ms);
                (d.reminded, d.unsent) = (next.reminded, next.unsent);
                keep_dispute(tx, &d).await?;
                if told {
                    tell_dispute(tx, &d, false).await?;
                }
                Ok(())
            })
        })
        .await
    }

    /// The cleared payment that is disputed, by its reference at the processor.
    async fn clearing_of(&self, ctx: &mut Context, d: &Dispute) -> Result<Option<String>, Fault> {
        let (card, movement) = (d.card_id.clone(), d.movement_id.clone());
        let connector = d.connector.clone();
        transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let which = (card.clone(), movement.clone(), connector.clone());
            Box::pin(async move {
                let which = (which.0.as_str(), which.1.as_str(), which.2.as_str());
                Ok(tx.optional::<DisputedClearing>(which).await?.map(|f| f.0))
            })
        })
        .await
    }

    async fn file(&self, ctx: &mut Context, id: &str) -> Result<(), Fault> {
        let (row, d) = self.dispute_now(ctx, id).await?;
        if !d.unsent {
            return Ok(());
        }
        let processor = &self.parts.processor;
        let mut next = d.clone();
        next.unsent = false;
        if d.state == "withdrawn" {
            let Some(reference) = &d.reference else {
                return Ok(());
            };
            if processor.withdraw_dispute(reference).await != Said::Done(()) {
                return Ok(());
            }
        } else if d.state == "raised" {
            let clearing = self.clearing_of(ctx, &d).await?;
            let (Some(card_ref), Some(clearing)) = (row.processor_ref, clearing) else {
                return Ok(());
            };
            let filing = Filing {
                key: d.id.clone(),
                card_ref,
                clearing,
                amount: amount_of(&d.currency, d.amount_minor)?,
                reason: d.reason.clone(),
                answers: d.answers.clone(),
                evidence: d.evidence.clone(),
            };
            match processor.raise_dispute(&filing).await {
                Said::Done(filed) => {
                    "with_processor".clone_into(&mut next.state);
                    next.reference = Some(filed.reference);
                    next.deadline_ms = filed.deadline.map(kit_ids::Instant::unix_millis);
                    if !filed.complete {
                        self.parts.alerts.raise("card.evidenceByHand", &d.card_id);
                    }
                }
                Said::Refused => self.parts.alerts.raise("card.disputeRefused", &d.card_id),
                Said::Unconfirmed => return Ok(()),
            }
        }
        self.moved(ctx, &d, next).await
    }

    /// Reminds of missing evidence, and at the deadline sends what there is (`CRD-072`).
    async fn deadline(&self, ctx: &mut Context, id: &str) -> Result<(), Fault> {
        let (_, d) = self.dispute_now(ctx, id).await?;
        let Some(deadline) = d.deadline_ms.filter(|_| d.state == "evidence_needed") else {
            return Ok(());
        };
        let now = self.now_ms();
        let mut next = d.clone();
        if now >= deadline {
            if let Some(reference) = &d.reference {
                // What there is goes; the dispute is lost whether or not it arrives.
                let _ = self
                    .parts
                    .processor
                    .add_evidence(reference, &d.evidence)
                    .await;
            }
            "lost".clone_into(&mut next.state);
            next.ended_ms = Some(now);
        } else if !d.reminded
            && now >= deadline.saturating_sub(millis(self.settings().evidence_reminder))
        {
            next.reminded = true;
        } else {
            return Ok(());
        }
        self.moved(ctx, &d, next).await
    }

    /// The provisional credit, its return and the chargeback (`CRD-073`, `CRD-074`).
    async fn money_of(&self, ctx: &mut Context, id: &str) -> Result<(), Fault> {
        let settings = self.settings();
        let (row, d) = self.dispute_now(ctx, id).await?;
        if d.credit == "none" && d.is_open() && settings.provisional_credit.is_some() {
            self.mark(ctx, id, |d| {
                if d.is_open() && d.credit == "none" {
                    "due".clone_into(&mut d.credit);
                }
            })
            .await?;
        }
        let (_, d) = self.dispute_now(ctx, id).await?;
        if d.credit == "due" {
            let Some(movement) = self.give(ctx, &row, &d, BookKind::DisputeCredit).await? else {
                return Ok(());
            };
            self.mark(ctx, id, move |d| {
                if d.credit == "due" {
                    "given".clone_into(&mut d.credit);
                    d.credit_movement = Some(movement.clone());
                }
            })
            .await?;
        }
        let (row, d) = self.dispute_now(ctx, id).await?;
        let notice = millis(settings.provisional_debit_notice);
        let ended = d.ended_ms.unwrap_or(i64::MAX);
        if d.credit == "given"
            && d.back == "none"
            && ["lost", "withdrawn"].contains(&d.state.as_str())
            && self.now_ms() >= ended.saturating_add(notice)
        {
            if self
                .give(ctx, &row, &d, BookKind::DisputeCreditBack)
                .await?
                .is_some()
            {
                self.mark(ctx, id, |d| "done".clone_into(&mut d.back))
                    .await?;
            }
        } else if d.state == "won"
            && d.chargeback == "none"
            && d.credit != "due"
            && self
                .give(ctx, &row, &d, BookKind::Chargeback)
                .await?
                .is_some()
        {
            self.mark(ctx, id, |d| "done".clone_into(&mut d.chargeback))
                .await?;
        }
        Ok(())
    }

    async fn mark<F>(&self, ctx: &mut Context, id: &str, change: F) -> Result<(), Fault>
    where
        F: Fn(&mut Dispute) + Clone + Send + Sync + 'static,
    {
        let id = id.to_owned();
        transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let (id, change) = (id.clone(), change.clone());
            Box::pin(async move {
                let (_, mut d) = locked_dispute(tx, &id).await?;
                change(&mut d);
                keep_dispute(tx, &d).await
            })
        })
        .await
    }

    /// Books one movement of a dispute; gives it once it is booked. What a return cannot take
    /// is a debt.
    async fn give(
        &self,
        ctx: &mut Context,
        row: &Row,
        d: &Dispute,
        kind: BookKind,
    ) -> Result<Option<String>, Fault> {
        let name = match kind {
            BookKind::DisputeCredit => "credit",
            BookKind::DisputeCreditBack => "back",
            _ => "chargeback",
        };
        let booking = Booking {
            key: format!("{}:{name}", d.id),
            kind,
            card: row.card_id()?,
            holder: PartyId::parse(&row.holder).map_err(|_| Fault::Damaged("holder"))?,
            funding: row.funding_ref.clone(),
            amount: amount_of(&d.currency, d.amount_minor)?,
            cash: false,
            movement: d.credit_movement.clone(),
            hold: None,
        };
        let Booked::Done {
            movement,
            shortfall,
        } = self.parts.money.book(&booking).await
        else {
            return Ok(None);
        };
        let may_fall_short = kind == BookKind::DisputeCreditBack;
        if shortfall != 0 && !(may_fall_short && (0..=d.amount_minor).contains(&shortfall)) {
            self.parts.alerts.raise("card.bookingAnswer", &row.id);
            return Ok(None);
        }
        if shortfall > 0 {
            let (module, card, key) = (self.clone(), row.id.clone(), booking.key.clone());
            transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
                let (module, card, key) = (module.clone(), card.clone(), key.clone());
                Box::pin(async move {
                    let row = crate::store::lock(tx, &card).await?;
                    module.owe(tx, &row, None, &key, shortfall).await
                })
            })
            .await?;
        }
        Ok(Some(movement))
    }
}
