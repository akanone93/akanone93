// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The payout of an approved batch and its outcomes (settlement.md 3.1). The order is stored
//! before it is submitted, so that after a stop the same order under the same key is asked for
//! again, never a second one. An unknown outcome leaves the batch `paying`.

use kit_db::{Context, Tx};
use kit_flow::{Boundary, Moment};
use serde_json::{Value, json};

use crate::crash::Stops;
use crate::fault::{Fault, down, not_found};
use crate::module::{
    SettlementModule, Stored, cause, hold, load, money, publish, reason, rows, stored,
};
use crate::ports::{Destination, Outside, PayOrder, Payment, Standing};
use crate::queries::{
    AccountOwner, AccountReturned, Accounts, FinishPaying, InsertPayout, LastPayout,
    LockCounterparty, MarkReturned, PayoutByMovement, PayoutOutcome, Signers, StartPaying, Version,
};
use crate::sides::Level;
use crate::{
    SettlementBatchFailed, SettlementBatchPaid, SettlementBatchState as State, SettlementEvent,
    SettlementPayTo,
};

/// Where a payout goes.
pub(crate) enum Target {
    To(&'static str, String),
    /// No account is active: the batch waits (`STL-004`).
    Waits,
}

impl<O: Outside> SettlementModule<O> {
    /// The newest account of the counterparty that the register calls active (`STL-003`).
    pub(crate) async fn account(
        &self,
        ctx: &mut Context,
        counterparty: &str,
        party: &str,
    ) -> Result<Result<Destination, Option<kit_ids::Instant>>, Fault> {
        let mut waiting = None;
        for (id, owner) in rows!(ctx, Accounts, (counterparty,))? {
            let entry = self.outside.destination(&id).await.map_err(|_| down())?;
            let Some(entry) = entry else { continue };
            let ours = entry.destination_id == id
                && entry.counterparty == counterparty
                && entry.party_id == party
                && owner == party;
            if ours && entry.active && !entry.ended {
                return Ok(Ok(entry));
            }
            if ours && !entry.ended {
                waiting = entry.usable_from.or(waiting);
            }
        }
        Ok(Err(waiting))
    }

    /// Where this batch goes: what was confirmed for it, or else what the agreement says.
    async fn target(&self, ctx: &mut Context, found: &Stored) -> Result<Target, Fault> {
        let batch = &found.batch;
        let counterparty = batch.counterparty.as_str();
        let agreement = batch.agreement_id.to_string();
        let number =
            i32::try_from(batch.agreement_version).map_err(|_| Fault::Damaged("version"))?;
        let version = rows!(ctx, Version, (agreement.as_str(), number))?.pop();
        let version = version.ok_or(Fault::Damaged("agreement"))?;
        let pay_to = found.pay_to.as_deref().unwrap_or(version.6.as_str());
        if pay_to == "wallet" {
            let wallet = match found.destination_id.clone().or(version.7) {
                Some(wallet) => Some(wallet),
                None => {
                    self.outside
                        .wallet_of(counterparty, batch.currency.code())
                        .await
                }
            };
            return Ok(wallet.map_or(Target::Waits, |w| Target::To("wallet", w)));
        }
        let party = batch.party_id.map_or_else(String::new, |p| p.to_string());
        Ok(match self.account(ctx, counterparty, &party).await? {
            // A payout at once goes only to the account that was confirmed for it.
            Ok(entry)
                if found
                    .destination_id
                    .as_ref()
                    .is_none_or(|d| *d == entry.destination_id) =>
            {
                Target::To("account", entry.destination_id)
            }
            Ok(_) | Err(_) => Target::Waits,
        })
    }

    /// Whether the account is new in the sense of `settlement.warnings`.
    async fn is_new(&self, destination_id: &str, found: &Stored) -> Result<bool, Fault> {
        let entry = self
            .outside
            .destination(destination_id)
            .await
            .map_err(|_| down())?;
        let terms = self
            .outside
            .terms(found.batch.currency.code())
            .await
            .ok_or_else(down)?;
        let age = i64::from(terms.new_account_days).saturating_mul(86_400_000);
        let since = entry
            .and_then(|e| e.usable_from)
            .map(kit_ids::Instant::unix_millis);
        let now = self.clock.now().unix_millis();
        // An account of unknown age is new.
        Ok(since.is_none_or(|since| now.saturating_sub(since) < age))
    }

    /// Submits the payout of an approved batch, finds out what became of one under way, or
    /// carries a failed one.
    /// Returns the batch as it then is.
    ///
    /// # Errors
    /// The batch is not found, or a part gave no answer; nothing is paid then.
    pub(crate) async fn settle(&self, ctx: &mut Context, id: &str) -> Result<Stored, Fault> {
        let found = load(ctx, id).await?.ok_or_else(not_found)?;
        match found.batch.state {
            State::Approved => self.start(ctx, id, &found).await?,
            State::Paying => self.recover(ctx, id, &found).await?,
            State::Failed => self.carry_failed(ctx, id, &found).await?,
            _ => {}
        }
        load(ctx, id).await?.ok_or_else(not_found)
    }

    async fn start(&self, ctx: &mut Context, id: &str, found: &Stored) -> Result<(), Fault> {
        let batch = &found.batch;
        let counterparty = batch.counterparty.as_str();
        let by_staff = found.decided_by.as_deref() == Some("staff");
        if !by_staff {
            match self.outside.standing(counterparty).await {
                Standing::Active => {}
                Standing::Suspended => return self.stop(ctx, id, "suspended").await,
                Standing::Unknown => return Ok(()),
            }
        }
        let Target::To(pay_to, destination) = self.target(ctx, found).await? else {
            return Ok(());
        };
        if !self
            .may_leave(ctx, counterparty, (pay_to, &destination))
            .await?
        {
            return Ok(());
        }
        if !by_staff && pay_to == "account" && self.is_new(&destination, found).await? {
            return self.stop(ctx, id, "new_account").await;
        }
        let money = batch.currency.code();
        let destination = destination.as_str();
        let stops = &self.stops;
        stops.point()?;
        let boundary = Boundary::new("settlement.Start", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let order = ctx
            .transaction_boxed(cause("settlement.StartPayout"), |tx| {
                Box::pin(async move {
                    let party = tx
                        .optional::<LockCounterparty>((counterparty, money))
                        .await?;
                    let suspended = party.ok_or_else(not_found)?.3;
                    let now = stored(tx, id).await?.ok_or_else(not_found)?;
                    if now.batch.state != State::Approved
                        || suspended && now.decided_by.as_deref() != Some("staff")
                    {
                        return Ok::<_, Fault>(false);
                    }
                    tx.run::<InsertPayout>((id, pay_to, destination)).await?;
                    stops.point()?;
                    tx.run::<StartPaying>((id,)).await?;
                    stops.point()?;
                    Ok(true)
                })
            })
            .await?;
        if !order {
            return Ok(());
        }
        stops.point()?;
        let now = load(ctx, id).await?.ok_or_else(not_found)?;
        self.submit(ctx, id, &now).await
    }

    /// Whether money may leave now: no stop order covers the way (`STL-092`), and the level of the
    /// platform allows it (`STL-093`). In `safe` only the wallet and accounts used before are open.
    async fn may_leave(
        &self,
        ctx: &mut Context,
        counterparty: &str,
        (pay_to, destination): (&str, &str),
    ) -> Result<bool, Fault> {
        if !self.outside.exit_open(counterparty).await {
            return Ok(false);
        }
        match self.outside.level().await {
            Some(Level::Normal) => Ok(true),
            Some(Level::Safe) if pay_to == "wallet" => Ok(true),
            Some(Level::Safe) => {
                let ask = json!({"counterparty": counterparty, "destinationId": destination});
                let used = self.look_up(ctx, "used_before", &ask, &Value::Null).await?;
                Ok(used == Value::Bool(true))
            }
            Some(Level::ReadOnly | Level::Closed) | None => Ok(false),
        }
    }

    async fn stop(&self, ctx: &mut Context, id: &str, why: &str) -> Result<(), Fault> {
        let boundary = Boundary::new("settlement.Stop", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(cause("settlement.Hold"), |tx| {
            Box::pin(async move { hold(tx, id, why).await.map(|_| ()) })
        })
        .await
    }

    /// The order of the last attempt, with its number.
    async fn order(
        &self,
        ctx: &mut Context,
        id: &str,
        found: &Stored,
    ) -> Result<(i32, PayOrder), Fault> {
        let last = rows!(ctx, LastPayout, (id,))?
            .pop()
            .ok_or(Fault::Damaged("payout"))?;
        let (attempt, amount, pay_to, destination_id, ..) = last;
        let signers = rows!(ctx, Signers, (id,))?.pop();
        let order = PayOrder {
            key: format!("{id}.{attempt}"),
            batch: found.batch.clone(),
            pay_to,
            destination_id,
            amount,
            signers: signers.map(|r| (r.0, r.1)),
        };
        Ok((attempt, order))
    }

    async fn submit(&self, ctx: &mut Context, id: &str, found: &Stored) -> Result<(), Fault> {
        let (attempt, order) = self.order(ctx, id, found).await?;
        // Nothing is sent to an account that has ended since the payout began.
        let counterparty = found.batch.counterparty.as_str();
        let account = order.destination_id.as_str();
        let held = rows!(ctx, AccountOwner, (counterparty, account))?.pop();
        if held.is_some_and(|(_, ended)| ended) {
            let answer = Payment::Failed {
                movement_id: None,
                reason: "account_ended".to_owned(),
            };
            return self.apply(ctx, id, attempt, answer).await;
        }
        let answer = self.outside.pay(&order).await;
        self.stops.point()?;
        self.apply(ctx, id, attempt, answer).await?;
        self.stops.point()
    }

    /// After a stop or an unknown answer: what `movement` knows under the key of the attempt.
    async fn recover(&self, ctx: &mut Context, id: &str, found: &Stored) -> Result<(), Fault> {
        let (attempt, order) = self.order(ctx, id, found).await?;
        match self.outside.payment(&order.key).await {
            // Nothing was submitted: the same order under the same key.
            Payment::NotSent => {
                let to = (order.pay_to.as_str(), order.destination_id.as_str());
                if self
                    .may_leave(ctx, found.batch.counterparty.as_str(), to)
                    .await?
                {
                    return self.submit(ctx, id, found).await;
                }
                Ok(())
            }
            answer => self.apply(ctx, id, attempt, answer).await,
        }
    }

    /// Stores what `movement` says about one attempt. Anything that is not certain changes
    /// nothing.
    async fn apply(
        &self,
        ctx: &mut Context,
        id: &str,
        attempt: i32,
        answer: Payment,
    ) -> Result<(), Fault> {
        let stops = &self.stops;
        let boundary = Boundary::new("settlement.Apply", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(cause("settlement.Outcome"), |tx| {
            let answer = answer.clone();
            Box::pin(async move { outcome(tx, stops, id, attempt, &answer).await })
        })
        .await
    }

    /// The bank has sent a completed payout back (`STL-025`). Believed only if `movement`
    /// says so; the amount comes with the lines of the ledger into the next batch.
    pub(crate) async fn returned(&self, ctx: &mut Context, movement_id: &str) -> Result<(), Fault> {
        let row = rows!(ctx, PayoutByMovement, (movement_id,))?.pop();
        let Some((id, attempt, destination, pay_to)) = row else {
            return Ok(());
        };
        let key = format!("{id}.{attempt}");
        let said = self.outside.payment(&key).await;
        if said
            != (Payment::Returned {
                movement_id: movement_id.to_owned(),
            })
        {
            return Ok(());
        }
        let (id, destination, pay_to) = (id.as_str(), destination.as_str(), pay_to.as_str());
        let boundary = Boundary::new("settlement.Returned", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(cause("settlement.Returned"), |tx| {
            Box::pin(async move {
                let batch = stored(tx, id).await?.ok_or(Fault::Damaged("batch"))?.batch;
                bounced(tx, id, attempt, &batch, (pay_to, destination)).await
            })
        })
        .await
    }
}

/// A completed payout that came back: told once, and its account waits for its owner.
async fn bounced(
    tx: &mut Tx<'_>,
    id: &str,
    attempt: i32,
    batch: &crate::SettlementBatch,
    (pay_to, destination): (&str, &str),
) -> Result<(), Fault> {
    if tx.run::<MarkReturned>((id, attempt)).await? == 0 {
        return Ok(());
    }
    if pay_to == "account" {
        let counterparty = batch.counterparty.as_str();
        tx.run::<AccountReturned>((counterparty, destination))
            .await?;
    }
    failed(tx, id, batch, "returned").await
}

async fn failed(
    tx: &mut Tx<'_>,
    id: &str,
    batch: &crate::SettlementBatch,
    why: &str,
) -> Result<(), Fault> {
    let next = match why {
        "returned" => "confirm_account",
        _ => "check_account",
    };
    let event = SettlementEvent::BatchFailed(SettlementBatchFailed {
        batch_id: batch.id,
        counterparty: batch.counterparty.clone(),
        party_id: batch.party_id,
        amount: batch.payout,
        reason_code: reason(why)?,
        next_step: reason(next)?,
    });
    publish(tx, id, &event).await
}

/// The movement that an answer is about, and whether the answer says anything at all.
fn about(answer: &Payment) -> (bool, Option<&str>) {
    match answer {
        Payment::Completed { movement_id, .. }
        | Payment::Pending { movement_id }
        | Payment::Returned { movement_id } => (true, Some(movement_id)),
        Payment::Failed { movement_id, .. } => (true, movement_id.as_deref()),
        Payment::NotSent | Payment::Unknown => (false, None),
    }
}

async fn outcome(
    tx: &mut Tx<'_>,
    stops: &Stops,
    id: &str,
    asked: i32,
    answer: &Payment,
) -> Result<(), Fault> {
    let found = stored(tx, id).await?.ok_or_else(not_found)?;
    let batch = found.batch;
    let (money_code, party) = (batch.currency.code(), batch.counterparty.as_str());
    tx.optional::<LockCounterparty>((party, money_code)).await?;
    let last = tx
        .optional::<LastPayout>((id,))
        .await?
        .ok_or(Fault::Damaged("payout"))?;
    let (attempt, amount, pay_to, destination, _, under) = last;
    let (says, movement) = about(answer);
    let formed = movement.is_none_or(|m| kit_ids::MovementId::parse(m).is_ok());
    // An answer to an earlier attempt says nothing about this one, and once a movement is
    // stored only an answer about that one is believed.
    let other = under.is_some() && under.as_deref() != movement;
    if !says || !formed || attempt != asked || other {
        return Ok(());
    }
    let (word, why) = match answer {
        // Another amount than the one ordered is not an answer to this order.
        Payment::Completed { amount: moved, .. } if *moved == amount => ("completed", None),
        Payment::Returned { .. } => ("completed", None),
        Payment::Failed { reason, .. } => ("failed", Some(reason.as_str())),
        Payment::Pending { .. } => {
            let pending = (id, attempt, "pending", movement, None);
            tx.run::<PayoutOutcome>(pending).await?;
            return Ok(());
        }
        _ => return Ok(()),
    };
    let why = why.map(reason).transpose()?;
    let why = why.as_ref().map(kit_contract::Code::as_str);
    if tx
        .run::<PayoutOutcome>((id, attempt, word, movement, why))
        .await?
        == 0
    {
        return Ok(());
    }
    let state = if word == "completed" {
        "paid"
    } else {
        "failed"
    };
    stops.point()?;
    tx.run::<FinishPaying>((id, state, movement)).await?;
    stops.point()?;
    if state == "failed" {
        return failed(tx, id, &batch, why.unwrap_or("unknown")).await;
    }
    paid(tx, id, &batch, (amount, &pay_to, movement)).await?;
    // The bank has sent it back before anybody asked: completed, and then returned.
    if matches!(answer, Payment::Returned { .. }) {
        return bounced(tx, id, attempt, &batch, (&pay_to, &destination)).await;
    }
    Ok(())
}

async fn paid(
    tx: &mut Tx<'_>,
    id: &str,
    batch: &crate::SettlementBatch,
    (amount, pay_to, movement): (i64, &str, Option<&str>),
) -> Result<(), Fault> {
    let movement = movement.and_then(|m| kit_ids::MovementId::parse(m).ok());
    let event = SettlementEvent::BatchPaid(SettlementBatchPaid {
        batch_id: batch.id,
        counterparty: batch.counterparty.clone(),
        party_id: batch.party_id,
        amount: money(batch, amount),
        currency: batch.currency,
        pay_to: if pay_to == "wallet" {
            SettlementPayTo::Wallet
        } else {
            SettlementPayTo::Account
        },
        movement_id: movement.ok_or(Fault::Damaged("movement"))?,
    });
    publish(tx, id, &event).await
}
