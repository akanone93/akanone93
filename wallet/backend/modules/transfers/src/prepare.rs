// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `transfer.Prepare` (TRF-020 to TRF-029): the kind of transfer and the quote of movement.
//! Nothing is submitted, approved or booked here. What movement does not carry yet, it
//! refuses, and the refusal is passed on.

use kit_contract::{Admitted, Code};
use kit_db::{Cause, Context, RowId};
use kit_ids::{Instant, QuoteId};
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::check::{Stored, needs_confirmation, typed};
use crate::fault::{Fault, invalid, not_found, unbuilt};
use crate::module::{TransferModule, customer};
use crate::once::Once;
use crate::ports::{Endpoint, Outside, QuoteAsk, Quoted, Wallet};
use crate::queries::{InsertPrepared, Instant as InstantPayments, PreparedOf};
use crate::receiver::{Details, Found, Target};
use crate::records::{bytes, code};
use crate::{
    PrepareRequest, PrepareResponse, TransferError, TransferNameResult, TransferQuote,
    TransferReceiver, TransferRoute, TransferSource, op,
};

const NAME: &str = "transfer.Prepare";

/// Where the money comes from, after it was checked to be the sender's.
pub(crate) struct Source {
    pub(crate) end: Endpoint,
}

/// What is about to be quoted.
pub(crate) struct Plan {
    pub(crate) ask: QuoteAsk,
    /// The currency of what arrives.
    pub(crate) received: Currency,
    pub(crate) payee: Option<String>,
    pub(crate) check: Option<Stored>,
    pub(crate) next_batch: Option<String>,
}

pub(crate) fn wallet_end(wallet: &str) -> Endpoint {
    Endpoint {
        kind: "wallet".to_owned(),
        reference: wallet.to_owned(),
    }
}

/// The type between wallets and accounts of the same customer (TRF-022).
fn own(source: Source, wallet: &Wallet, amount: Money) -> Result<Plan, Fault> {
    if !wallet.may_receive {
        return Err(TransferError::PayeeNotUsable.into());
    }
    if source.end.reference == wallet.wallet_id {
        return Err(invalid("receiver"));
    }
    let movement_type = if wallet.currency == amount.currency() {
        "own_transfer"
    } else {
        "fx_conversion"
    };
    Ok(Plan {
        ask: QuoteAsk {
            movement_type: movement_type.to_owned(),
            source: source.end,
            destination: wallet_end(&wallet.wallet_id),
            amount,
        },
        received: wallet.currency,
        payee: None,
        check: None,
        next_batch: None,
    })
}

/// Whether the quote of movement is the one that was asked for.
pub(crate) fn verify(quoted: &Quoted, plan: &Plan) -> Result<(), Fault> {
    let (ask, quote) = (&plan.ask, &quoted.quote);
    let act = match ask.movement_type.as_str() {
        "own_transfer" | "fx_conversion" => "payment_own",
        _ => "payment_send",
    };
    let currency = ask.amount.currency();
    let same = quoted.source == ask.source
        && quoted.destination == ask.destination
        && quote.movement_type.as_str() == ask.movement_type
        && quote.amount == ask.amount;
    let total =
        quote.total.currency() == currency && quote.total.minor_units() >= ask.amount.minor_units();
    let received = quote.received.currency() == plan.received
        && quote.received.minor_units() > 0
        && (plan.received != currency || quote.received.minor_units() <= ask.amount.minor_units());
    let charges = quote
        .charges
        .iter()
        .all(|charge| charge.amount.currency() == currency && charge.amount.minor_units() >= 0);
    let shown = quote.content.as_ref().is_some_and(|content| {
        content.act.as_str() == act && content.r#ref.as_str() == quote.quote_id.to_string()
    });
    if same && total && received && charges && shown {
        Ok(())
    } else {
        Err(Fault::Damaged("quote"))
    }
}

fn warnings(check: Option<&Stored>, batch: bool) -> Result<Vec<Code>, Fault> {
    let named = check.and_then(|check| match check.result {
        TransferNameResult::Match => None,
        TransferNameResult::NotPossible => Some("name_not_checked"),
        TransferNameResult::Timeout => Some("name_check_timeout"),
        TransferNameResult::CloseMatch | TransferNameResult::NoMatch => Some("name_differs"),
    });
    let batch = batch.then_some("next_batch");
    named.into_iter().chain(batch).map(code).collect()
}

/// What is kept with the key: enough to ask movement for the same quote again, and no name.
fn marker(plan: &Plan, quote: &str) -> String {
    let ask = &plan.ask;
    json!({
        "quote": quote,
        "type": ask.movement_type,
        "from": [ask.source.kind, ask.source.reference],
        "to": [ask.destination.kind, ask.destination.reference],
        "amount": ask.amount.minor_units(),
        "currency": ask.amount.currency().code(),
        "received": plan.received.code(),
        "payee": plan.payee,
        "check": plan.check.as_ref().map(|c| c.id.clone()),
        "batch": plan.next_batch,
    })
    .to_string()
}

impl<O: Outside> TransferModule<O> {
    pub(crate) async fn quote(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Prepare>,
        request: PrepareRequest,
    ) -> Result<PrepareResponse, Fault> {
        let party = customer(admitted)?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = self.begin(ctx, &once, NAME).await? {
            return self.replay(ctx, admitted, &once, &first).await;
        }
        if request.return_of.is_some() && request.request_id.is_some() {
            return Err(unbuilt());
        }
        if request.amount.minor_units() <= 0 {
            return Err(invalid("amount"));
        }
        let asked = match &request.request_id {
            Some(id) => Some(self.payable(ctx, &party, &id.to_string()).await?),
            None => None,
        };
        let back = request.return_of.map(|movement| movement.to_string());
        if let Some(back) = &back {
            self.returnable(ctx, &party, back, "").await?;
        }
        let source = self.source(&party, &request.source, request.amount).await?;
        let plan = self.plan(ctx, &party, &once, source, &request).await?;
        if let Some(asked) = &asked {
            asked.fits(&plan.ask)?;
        }
        let quoted = self.ask_movement(admitted, &once, &plan).await?;
        self.record(ctx, &party, &plan, &quoted.quote).await?;
        if let Some(asked) = &asked {
            self.hold(ctx, asked, &quoted.quote).await?;
        }
        if let Some(back) = &back {
            self.hold_return(ctx, back, &quoted.quote).await?;
        }
        let mark = marker(&plan, &quoted.quote.quote_id.to_string());
        let kept = self.end(ctx, &once, NAME, mark.clone()).await?;
        if kept != mark {
            return self.replay(ctx, admitted, &once, &kept).await;
        }
        self.respond(&plan, quoted.quote).await
    }

    pub(crate) async fn source(
        &self,
        party: &str,
        source: &TransferSource,
        amount: Money,
    ) -> Result<Source, Fault> {
        let (end, currency) = match source {
            TransferSource::WalletId(id) => {
                let id = id.to_string();
                let wallet = self.outside.by_id(&id).await?;
                let wallet = wallet.filter(|w| w.wallet_id == id && w.owner == party);
                let wallet = wallet.ok_or_else(not_found)?;
                (wallet_end(&id), wallet.currency)
            }
            TransferSource::AccountId(id) => {
                let id = id.to_string();
                let account = self.outside.linked_account(party, &id).await?;
                let account = account.filter(|a| a.may_debit).ok_or_else(not_found)?;
                let end = Endpoint {
                    kind: "account".to_owned(),
                    reference: id,
                };
                (end, account.currency)
            }
        };
        if currency != amount.currency() {
            return Err(invalid("amount"));
        }
        Ok(Source { end })
    }

    async fn plan(
        &self,
        ctx: &mut Context,
        party: &str,
        once: &Once,
        source: Source,
        request: &PrepareRequest,
    ) -> Result<Plan, Fault> {
        if let Some(back) = &request.return_of {
            // The sender is read from the payment itself: a named receiver is not taken.
            if request.receiver.is_some() || request.route.is_some() {
                return Err(invalid("receiver"));
            }
            let back = back.to_string();
            return self
                .way_back(ctx, party, once, source, &back, request.amount)
                .await;
        }
        let receiver = request.receiver.as_ref().ok_or(invalid("receiver"))?;
        let name = typed(request.name.as_ref())?;
        let target = match receiver {
            TransferReceiver::PayeeId(id) => self.load(ctx, party, &id.to_string()).await?,
            receiver => match self.find(ctx, party, receiver).await? {
                Found::Own(wallet) => return own(source, &wallet, request.amount),
                found => self.payee_of(ctx, party, once, found, false).await?,
            },
        };
        if !target.payee.usable() {
            return Err(TransferError::PayeeNotUsable.into());
        }
        let mut plan = self.route(ctx, party, source, &target, request).await?;
        let check = self
            .name_check(ctx, party, once, &target, name.as_deref())
            .await?;
        // The sender confirms the check that counts now, and no other one (TRF-012).
        let accepted = request.accepted_check_id.as_ref();
        let confirmed = match accepted {
            Some(id) => bytes(id.as_str())? == bytes(&check.id)?,
            None => false,
        };
        if !confirmed && (accepted.is_some() || needs_confirmation(check.result)) {
            return Err(TransferError::NameConfirmationNeeded.into());
        }
        plan.check = Some(check);
        Ok(plan)
    }

    /// The type and the destination for a payee (TRF-021, TRF-027, TRF-028).
    async fn route(
        &self,
        ctx: &mut Context,
        party: &str,
        source: Source,
        target: &Target,
        request: &PrepareRequest,
    ) -> Result<Plan, Fault> {
        let amount = request.amount;
        let from_core = source.end.kind == "account";
        let mut next_batch = None;
        let (movement_type, destination, received) = match (&target.details, &target.wallet) {
            (Details::Person(_), Some(wallet)) => {
                let movement_type = if from_core {
                    "account_transfer"
                } else {
                    "p2p_transfer"
                };
                let end = wallet_end(&wallet.wallet_id);
                (movement_type, end, wallet.currency)
            }
            (Details::Person(_), None) => return Err(Fault::Damaged("wallet")),
            (Details::Account(account), _) => {
                let reference = target.payee.external_ref.clone();
                let end = Endpoint {
                    kind: "bank_account".to_owned(),
                    reference: reference.ok_or(Fault::Damaged("payee"))?,
                };
                let movement_type = if from_core {
                    "account_transfer"
                } else {
                    let route = request.route;
                    let (movement_type, batch) = self
                        .to_bank(ctx, party, &account.bank_code, amount, route)
                        .await?;
                    next_batch = batch;
                    movement_type
                };
                (movement_type, end, amount.currency())
            }
        };
        Ok(Plan {
            ask: QuoteAsk {
                movement_type: movement_type.to_owned(),
                source: source.end,
                destination,
                amount,
            },
            received,
            payee: Some(target.payee.id.clone()),
            check: None,
            next_batch,
        })
    }

    /// Instant where the bank and the amount allow it and the customer has it on, otherwise
    /// the next batch with its day.
    async fn to_bank(
        &self,
        ctx: &mut Context,
        party: &str,
        bank: &str,
        amount: Money,
        route: Option<TransferRoute>,
    ) -> Result<(&'static str, Option<String>), Fault> {
        let row = ctx
            .read_boxed(|rx| {
                Box::pin(async move { rx.optional::<InstantPayments>((party,)).await })
            })
            .await?;
        let on = row.is_some_and(|(on,)| on);
        if route == Some(TransferRoute::Instant) && !on {
            return Err(TransferError::InstantSwitchedOff.into());
        }
        let bank = self.outside.bank(bank).await?;
        let bank = bank.ok_or(TransferError::AccountNumberInvalid)?;
        let in_range = bank.instant.is_some_and(|(least, most)| {
            least.currency() == amount.currency()
                && most.currency() == amount.currency()
                && (least.minor_units()..=most.minor_units()).contains(&amount.minor_units())
        });
        if on && in_range && route != Some(TransferRoute::Batch) {
            return Ok(("instant_out", None));
        }
        Instant::parse(&format!("{}T00:00:00.000Z", bank.next_batch))
            .map_err(|_| Fault::Damaged("date"))?;
        Ok(("bank_transfer_out", Some(bank.next_batch)))
    }

    async fn ask_movement(
        &self,
        admitted: &Admitted<op::Prepare>,
        once: &Once,
        plan: &Plan,
    ) -> Result<Quoted, Fault> {
        // The same key for every repeat, so that movement gives the same quote.
        let key = once.derive(&self.keys, "quote");
        let quoted = self.outside.quote(admitted, key, &plan.ask).await?;
        verify(&quoted, plan)?;
        Ok(quoted)
    }

    /// Stores what the quote was asked for. A quote that already stands for something else
    /// is refused.
    pub(crate) async fn record(
        &self,
        ctx: &mut Context,
        party: &str,
        plan: &Plan,
        quote: &TransferQuote,
    ) -> Result<(), Fault> {
        let quote_id = quote.quote_id.to_string();
        let check = match &plan.check {
            Some(check) => Some((
                RowId::new(bytes(&check.id)?),
                needs_confirmation(check.result),
            )),
            None => None,
        };
        let currency = plan.ask.amount.currency().code();
        let quote_id = quote_id.as_str();
        ctx.transaction_boxed(Cause::operation(NAME), |tx| {
            Box::pin(async move {
                let amount = plan.ask.amount.minor_units();
                tx.run::<InsertPrepared>((
                    quote_id,
                    party,
                    plan.payee.as_deref(),
                    check.map(|c| c.0),
                    check.is_some_and(|c| c.1),
                    &plan.ask.movement_type,
                    amount,
                    currency,
                ))
                .await?;
                let stored = tx.optional::<PreparedOf>((quote_id,)).await?;
                let (owner, payee, was, in_currency, movement_type) =
                    stored.ok_or(Fault::Damaged("quote"))?;
                let same = owner == party
                    && payee == plan.payee
                    && was == amount
                    && in_currency == currency
                    && movement_type == plan.ask.movement_type;
                if !same {
                    return Err(Fault::Damaged("quote"));
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    pub(crate) async fn respond(
        &self,
        plan: &Plan,
        quote: TransferQuote,
    ) -> Result<PrepareResponse, Fault> {
        let check = match &plan.check {
            Some(check) => Some(self.check_view(check).await?),
            None => None,
        };
        let payee_id = plan.payee.as_deref().map(kit_ids::PayeeId::parse);
        Ok(PrepareResponse {
            warnings: warnings(plan.check.as_ref(), plan.next_batch.is_some())?,
            payee_id: payee_id.transpose().map_err(|_| Fault::Damaged("payee"))?,
            check,
            next_batch_date: plan
                .next_batch
                .as_deref()
                .map(kit_ids::CalendarDate::parse)
                .transpose()
                .map_err(|_| Fault::Damaged("date"))?,
            quote,
        })
    }

    /// The first answer of a key: the same quote of movement and the same check.
    async fn replay(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Prepare>,
        once: &Once,
        first: &str,
    ) -> Result<PrepareResponse, Fault> {
        let first: Value = serde_json::from_str(first).map_err(|_| Fault::Damaged("answer"))?;
        let text = |name: &str| first.get(name).and_then(Value::as_str);
        let need = |name: &str| text(name).ok_or(Fault::Damaged("answer"));
        let end = |name: &str| {
            let part = |place: usize| {
                let word = first.get(name).and_then(|v| v.get(place));
                word.and_then(Value::as_str).ok_or(Fault::Damaged("answer"))
            };
            Ok::<_, Fault>(Endpoint {
                kind: part(0)?.to_owned(),
                reference: part(1)?.to_owned(),
            })
        };
        let currency =
            |name: &str| Currency::parse(need(name)?).map_err(|_| Fault::Damaged("answer"));
        let minor = first.get("amount").and_then(Value::as_i64);
        let check = match text("check") {
            Some(id) => Some(self.stored_check(ctx, id).await?),
            None => None,
        };
        let plan = Plan {
            ask: QuoteAsk {
                movement_type: need("type")?.to_owned(),
                source: end("from")?,
                destination: end("to")?,
                amount: Money::new(
                    currency("currency")?,
                    minor.ok_or(Fault::Damaged("answer"))?,
                ),
            },
            received: currency("received")?,
            payee: text("payee").map(str::to_owned),
            check,
            next_batch: text("batch").map(str::to_owned),
        };
        let quoted = self.ask_movement(admitted, once, &plan).await?;
        if quoted.quote.quote_id
            != QuoteId::parse(need("quote")?).map_err(|_| Fault::Damaged("answer"))?
        {
            return Err(Fault::Damaged("quote"));
        }
        let response = self.respond(&plan, quoted.quote).await?;
        Ok(response)
    }
}
