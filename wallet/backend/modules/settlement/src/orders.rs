// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Payments that two people sign, the end of exceptions, and the money that the law has judged.
//! An order is stored before it is submitted, under a name that never changes.

use kit_contract::Admitted;
use kit_db::Context;
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use serde_json::{Value, json};

use crate::change::{Once, first, keep, once};
use crate::compare::two;
use crate::fault::{Fault, down, not_found};
use crate::module::{SettlementModule, cause};
use crate::ports::{Outside, Payment};
use crate::sides::{Level, Posting, Signing};
use crate::work::{DAMAGED, number, put, text, wire};
use crate::{
    PayCounterpartyRequest, PayCounterpartyResponse, ResolveExceptionRequest,
    ResolveExceptionResponse, SettlementError, SettlementPaymentPurpose as Purpose, op,
};

const PREPARE: &str = "wallet.settlement.prepare";

const fn missing(field: &'static str) -> Fault {
    Fault::General(GeneralError::InvalidRequest { field })
}

/// An order as it is stored.
fn posting(row: &Value) -> Result<Posting, Fault> {
    let maybe = |name| row.get(name).and_then(Value::as_str).map(str::to_owned);
    Ok(Posting {
        name: text(row, "name")?.to_owned(),
        purpose: text(row, "purpose")?.to_owned(),
        debit: text(row, "side")? == "debit",
        amount: number(row, "amount")?,
        currency: text(row, "currency")?.to_owned(),
        account_id: maybe("accountId"),
        counterparty: maybe("counterparty"),
        destination_id: maybe("destinationId"),
        about: maybe("movement"),
        signers: maybe("first").zip(maybe("second")),
    })
}

impl<O: Outside> SettlementModule<O> {
    /// Staff pays only in the normal level (`STL-093`).
    async fn open_for_staff(&self) -> Result<(), Fault> {
        match self.outside.level().await {
            Some(Level::Normal) => Ok(()),
            Some(_) => Err(Fault::General(GeneralError::ReducedService)),
            None => Err(down()),
        }
    }

    async fn signed_for(
        &self,
        (one, other): &(String, String),
        purpose: &str,
        (total, currency): (i64, &str),
    ) -> Result<(), Fault> {
        let signing = Signing {
            first: one,
            second: other,
            purpose,
            total,
            currency,
        };
        if self.outside.may_sign(&signing).await {
            Ok(())
        } else {
            Err(Fault::General(GeneralError::ApprovalRequired))
        }
    }

    /// A payment goes only to an account of the register that can be used now (`STL-045`).
    async fn registered(&self, destination: &str, counterparty: Option<&str>) -> Result<(), Fault> {
        let entry = self.outside.destination(destination).await;
        let entry = entry.map_err(|_| down())?;
        let now = self.clock.now();
        let good = entry.is_some_and(|e| {
            e.active
                && !e.ended
                && e.usable_from.is_none_or(|from| from <= now)
                && counterparty.is_none_or(|own| own == e.counterparty)
        });
        if !good {
            return Err(SettlementError::DestinationNotRegistered.into());
        }
        Ok(())
    }

    /// The most that may be paid, and since when earlier payments count against it.
    async fn most(
        &self,
        purpose: Purpose,
        counterparty: Option<&str>,
        currency: &str,
    ) -> Result<Option<(i64, String)>, Fault> {
        match (purpose, counterparty) {
            (Purpose::NetPayment, Some(counterparty)) => {
                let owed = self.outside.owed(counterparty, currency).await;
                let (ledger, reported) = owed.map_err(|_| down())?;
                Ok(Some((ledger.min(reported), "infinity".to_owned())))
            }
            (Purpose::IncomeWithdrawal, _) => {
                let own = self.outside.own_money(currency).await.map_err(|_| down())?;
                if !own.covered {
                    return Err(SettlementError::OwnMoneyExceeded.into());
                }
                Ok(Some((own.own_money, own.proven_at.to_string())))
            }
            _ => Ok(None),
        }
    }

    /// `PayCounterparty`.
    pub(crate) async fn pay_out_side(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::PayCounterparty>,
        request: &PayCounterpartyRequest,
    ) -> Result<PayCounterpartyResponse, Fault> {
        let o = once(admitted, request)?;
        if let Some(known) = self.known(ctx, "PayCounterparty", &o).await? {
            return Ok(known);
        }
        let signers = two(admitted, PREPARE)?;
        self.open_for_staff().await?;
        let orders = if request.purpose == Purpose::BookingOfTheDay {
            self.book_day(ctx, request, &signers).await?
        } else {
            self.order_payment(ctx, &o, request, &signers).await?
        };
        let mut movement_ids = Vec::new();
        for order in orders.as_array().ok_or(DAMAGED)? {
            let done = self.carry_out(ctx, order).await?;
            let id = done.get("movementId").and_then(Value::as_str);
            // Without a movement nobody knows yet; the worker asks again under the same name.
            let id = id.filter(|_| done.get("state") != Some(&json!("failed")));
            movement_ids.push(id.ok_or_else(down)?.parse().map_err(|_| DAMAGED)?);
        }
        let answer = PayCounterpartyResponse { movement_ids };
        self.kept(ctx, "PayCounterparty", &o, answer).await
    }

    async fn book_day(
        &self,
        ctx: &mut Context,
        request: &PayCounterpartyRequest,
        signers: &(String, String),
    ) -> Result<Value, Fault> {
        let run = request.run_id.ok_or(missing("run_id"))?.to_string();
        let ask = json!({"runId": run});
        let sum = self.look_up(ctx, "to_sign", &ask, &Value::Null).await?;
        let total = number(&sum, "total")?;
        let currency = sum
            .get("currency")
            .and_then(Value::as_str)
            .unwrap_or_default();
        self.signed_for(signers, "booking_of_the_day", (total, currency))
            .await?;
        let given = json!({"at": self.clock.now().to_string(), "total": total,
            "first": signers.0, "second": signers.1});
        let work = ("sign_booking", &ask, &given);
        self.note(ctx, "settlement.PayCounterparty", work).await
    }

    async fn order_payment(
        &self,
        ctx: &mut Context,
        o: &Once,
        request: &PayCounterpartyRequest,
        signers: &(String, String),
    ) -> Result<Value, Fault> {
        let amount = request.amount.ok_or(missing("amount"))?;
        let account = request.account_id.ok_or(missing("account_id"))?;
        let counterparty = request
            .counterparty
            .as_ref()
            .map(kit_contract::Code::as_str);
        let destination = request
            .destination_id
            .as_ref()
            .map(kit_contract::Code::as_str);
        let named = !matches!(request.purpose, Purpose::Supply | Purpose::IncomeWithdrawal);
        if named != counterparty.is_some() {
            return Err(missing("counterparty"));
        }
        if amount.minor_units() <= 0 {
            return Err(missing("amount"));
        }
        // A cost has already left; everything else needs its account.
        match destination {
            Some(id) => self.registered(id, counterparty).await?,
            None if request.purpose == Purpose::Cost => {}
            None => return Err(missing("destination_id")),
        }
        let currency = amount.currency().code();
        let purpose = request.purpose.code();
        self.signed_for(signers, purpose, (amount.minor_units(), currency))
            .await?;
        let mut given = json!({"at": self.clock.now().to_string(), "first": signers.0,
            "second": signers.1});
        if let Some((most, at)) = self.most(request.purpose, counterparty, currency).await? {
            put(&mut given, "most", most);
            put(&mut given, "mostAt", at);
        }
        let ask = json!({"name": format!("pay/{}/{}", o.key, o.caller), "purpose": purpose,
            "amount": amount.minor_units(), "currency": currency, "accountId": account.to_string(),
            "counterparty": counterparty, "destinationId": destination});
        let work = ("sign_payment", &ask, &given);
        self.note(ctx, "settlement.PayCounterparty", work).await
    }

    /// Submits a stored order and stores what `movement` says, if it is certain.
    pub(crate) async fn carry_out(&self, ctx: &mut Context, row: &Value) -> Result<Value, Fault> {
        if text(row, "state")? != "signed" {
            return Ok(row.clone());
        }
        let order = posting(row)?;
        // The booking of what the bank has already done moves nothing and always goes on.
        let books = ["settled", "unclear", "cost"].contains(&order.purpose.as_str());
        if !books && self.outside.level().await != Some(Level::Normal) {
            return Err(down());
        }
        self.stops.point()?;
        let (state, movement) = match self.outside.post(&order).await {
            Payment::Completed {
                movement_id,
                amount,
            } if amount == order.amount => ("done", Some(movement_id)),
            Payment::Pending { movement_id } => ("signed", Some(movement_id)),
            Payment::Failed { movement_id, .. } => ("failed", movement_id),
            _ => return Ok(row.clone()),
        };
        if movement
            .as_ref()
            .is_some_and(|m| kit_ids::MovementId::parse(m).is_err())
        {
            return Err(DAMAGED);
        }
        let ask = json!({"name": order.name, "state": state, "movementId": movement});
        let given = json!({"at": self.clock.now().to_string()});
        let work = ("note_posting", &ask, &given);
        self.note(ctx, "settlement.NotePosting", work).await
    }

    /// `ResolveException` (`STL-082`).
    pub(crate) async fn resolve(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ResolveException>,
        request: &ResolveExceptionRequest,
    ) -> Result<ResolveExceptionResponse, Fault> {
        let o = once(admitted, request)?;
        if let Some(known) = self.known(ctx, "ResolveException", &o).await? {
            return Ok(known);
        }
        let signers = two(admitted, PREPARE)?;
        let ask = kit_contract::Wire::write(request);
        let sum = self.look_up(ctx, "to_sign", &ask, &Value::Null).await?;
        if sum.is_null() {
            return Err(not_found());
        }
        let resolution = request.resolution.as_str();
        if resolution != "match" {
            self.open_for_staff().await?;
        }
        let total = (number(&sum, "total")?, text(&sum, "currency")?);
        self.signed_for(&signers, resolution, total).await?;
        let given = json!({"at": self.clock.now().to_string(), "first": signers.0,
            "second": signers.1});
        let work = ("resolve", &ask, &given);
        let done = self.note(ctx, "settlement.ResolveException", work).await?;
        for order in done
            .get("postings")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let after = self.carry_out(ctx, order).await?;
            if after.get("state") == Some(&json!("failed"))
                && order.get("state") != after.get("state")
            {
                return Err(Fault::General(GeneralError::ChangedMeanwhile));
            }
        }
        let now = self
            .look_up(ctx, "get_exception", &ask, &Value::Null)
            .await?;
        self.kept(ctx, "ResolveException", &o, wire(now)?).await
    }

    /// `wallets` has published that unclaimed money, a claim, an estate or a list for the
    /// authority is due: exactly one transfer for each item (`STL-094`).
    ///
    /// # Errors
    /// `BatchState` if a part did not answer; the news can come again.
    pub async fn item_due(&self, ctx: &mut Context, item_id: &str) -> Result<(), SettlementError> {
        self.take_item(ctx, item_id)
            .await
            .map_err(|_| SettlementError::BatchState)
    }

    async fn take_item(&self, ctx: &mut Context, item_id: &str) -> Result<(), Fault> {
        let item = self.outside.item(item_id).await.map_err(|_| down())?;
        let Some(item) = item.filter(|item| item.amount > 0) else {
            return Ok(());
        };
        let ask = json!({"itemId": item_id, "amount": item.amount, "currency": item.currency});
        let given = json!({"at": self.clock.now().to_string()});
        let orders = self
            .note(ctx, "settlement.TakeItem", ("take_item", &ask, &given))
            .await?;
        for order in orders.as_array().ok_or(DAMAGED)? {
            self.carry_out(ctx, order).await?;
        }
        Ok(())
    }

    pub(crate) async fn known<A: kit_contract::Wire + Send + 'static>(
        &self,
        ctx: &mut Context,
        operation: &'static str,
        o: &Once,
    ) -> Result<Option<A>, Fault> {
        self.boundaries
            .step_boundary(Boundary::new(operation, "known", Moment::BeforeChange));
        ctx.transaction_boxed(cause("settlement.Known"), |tx| {
            Box::pin(async move { first(tx, operation, o).await })
        })
        .await
    }

    /// Keeps the answer for its key; whoever was first gives the answer.
    pub(crate) async fn kept<A: kit_contract::Wire + Clone + Send + Sync + 'static>(
        &self,
        ctx: &mut Context,
        operation: &'static str,
        o: &Once,
        answer: A,
    ) -> Result<A, Fault> {
        let answer = &answer;
        self.boundaries
            .step_boundary(Boundary::new(operation, "keep", Moment::BeforeChange));
        ctx.transaction_boxed(cause("settlement.Keep"), |tx| {
            Box::pin(async move {
                if let Some(known) = first(tx, operation, o).await? {
                    return Ok::<_, Fault>(known);
                }
                keep(tx, operation, o, answer).await?;
                Ok(answer.clone())
            })
        })
        .await
    }
}
