// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `transfer.Prepare` (TRF-020 to TRF-029): the kind of transfer and the quote of movement.
//! Nothing is submitted, approved or booked here. What movement does not carry yet, it
//! refuses, and the refusal is passed on.

use kit_contract::{Admitted, Caller, Refused};
use kit_db::{Cause, Context, RowId};
use kit_flow::{Boundary, Moment};
use kit_ids::{Instant, QuoteId};
use kit_money::{Currency, Money};
use serde_json::Value;

use crate::abroad::RemitTerms;
use crate::acting::{Touches, wallet_of};
use crate::check::{Stored, needs_confirmation, typed};
use crate::fault::{Fault, invalid, not_found, unbuilt};
use crate::module::TransferModule;
use crate::once::Once;
use crate::ports::{Checked, Endpoint, Outside, QuoteAsk, Quoted, Seat, Wallet};
use crate::queries::{InsertPrepared, Instant as InstantPayments, PreparedOf};
use crate::quoted::{marker, verify, warnings};
use crate::receiver::{Details, Found, Looking, Target};
use crate::records::{bytes, code};
use crate::{
    PrepareRequest, PrepareResponse, TransferError, TransferQuote, TransferReceiver, TransferRoute,
    TransferSource, op,
};

pub(crate) const NAME: &str = "transfer.Prepare";
/// The code of `consent` for terms whose day has passed.
const TERMS_NOT_ACCEPTED: u16 = 1503;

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
    /// For a claim: the reference and keyed hash of the number.
    pub(crate) claim: Option<(String, [u8; 32])>,
    /// For a transfer abroad: what was asked for.
    pub(crate) remit: Option<RemitTerms>,
    /// Whether the register of reported accounts answered, where the account has to be looked up.
    pub(crate) looked_up: bool,
}

pub(crate) fn wallet_end(wallet: &str) -> Endpoint {
    Endpoint {
        kind: "wallet".to_owned(),
        reference: wallet.to_owned(),
    }
}

/// Whether another part has refused because terms were not accepted.
fn terms_open(refused: &Refused) -> bool {
    refused.failure.code().number() == TERMS_NOT_ACCEPTED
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
            counter: None,
            own: movement_type == "own_transfer",
            network_reference: None,
            movement_type: movement_type.to_owned(),
            source: source.end,
            destination: wallet_end(&wallet.wallet_id),
            amount,
        },
        received: wallet.currency,
        payee: None,
        check: None,
        next_batch: None,
        claim: None,
        remit: None,
        looked_up: true,
    })
}

impl<O: Outside> TransferModule<O> {
    pub(crate) async fn quote(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Prepare>,
        request: PrepareRequest,
    ) -> Result<PrepareResponse, Fault> {
        if request.counter.is_some() || admitted.principal().caller() == Caller::Agent {
            return Box::pin(self.quote_at_outlet(ctx, admitted, request)).await;
        }
        let wallet = wallet_of(Some(&request.source));
        let touches = Touches {
            wallet: wallet.as_deref(),
            amount: Some(request.amount),
        };
        let party = self.party_of(admitted, touches).await?;
        let once = Once::of(&self.keys, admitted, &request)?;
        if let Some(first) = self.begin(ctx, &once, NAME).await? {
            return self.replay(ctx, admitted, (&once, &first), None).await;
        }
        let back_too = request.request_id.is_some() || request.abroad.is_some();
        if request.return_of.is_some() && back_too {
            return Err(unbuilt());
        }
        if request.amount.minor_units() <= 0 {
            return Err(invalid("amount"));
        }
        let link = request.link_code.as_ref();
        if link.is_some() && request.request_id.is_none() {
            return Err(invalid("link_code"));
        }
        let asked = match &request.request_id {
            Some(id) => Some(self.payable(ctx, &party, &id.to_string(), link).await?),
            None => None,
        };
        let back = request.return_of.map(|movement| movement.to_string());
        if let Some(back) = &back {
            self.returnable(ctx, &party, back, "").await?;
        }
        let source = self.source(&party, &request.source, request.amount).await?;
        // The payer of a request need not name the receiver: the request holds the wallet.
        let mut plan = match &asked {
            Some(asked) if request.receiver.is_none() && request.abroad.is_none() => {
                let amount = request.amount;
                self.asked_plan(ctx, &once, &party, source, asked, amount)
                    .await?
            }
            _ => self.plan(ctx, &party, &once, source, &request).await?,
        };
        if let Some(asked) = &asked {
            asked.fits(&plan.ask)?;
        }
        let quoted = self.ask_begun(admitted, &once, &party, &mut plan).await?;
        self.record(ctx, &party, &plan, &quoted.quote).await?;
        if let Some(claim) = &plan.claim {
            let quote = quoted.quote.quote_id.to_string();
            self.record_claim(ctx, &quote, claim).await?;
        }
        if let Some(terms) = &plan.remit {
            self.record_remit(ctx, &quoted.quote, terms).await?;
        }
        if let Some(asked) = &asked {
            self.hold(ctx, asked, &quoted.quote).await?;
        }
        if let Some(back) = &back {
            self.hold_return(ctx, back, &quoted.quote).await?;
        }
        let mark = marker(&plan, &quoted.quote.quote_id.to_string());
        let kept = self.end(ctx, &once, NAME, mark.clone()).await?;
        if kept != mark {
            return self.replay(ctx, admitted, (&once, &kept), None).await;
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
        if let Some(order) = &request.abroad {
            let named = request.receiver.is_some() || request.name.is_some();
            if named || request.route.is_some() || request.request_id.is_some() {
                return Err(invalid("receiver"));
            }
            let amount = request.amount;
            return self.abroad_plan(party, once, source, order, amount).await;
        }
        let receiver = request.receiver.as_ref().ok_or(invalid("receiver"))?;
        let name = typed(request.name.as_ref())?;
        let target = match receiver {
            TransferReceiver::PayeeId(id) => self.load(ctx, party, &id.to_string()).await?,
            receiver => match self.find(ctx, party, receiver).await {
                Ok(Found::Own(wallet)) => return own(source, &wallet, request.amount),
                Ok(found) => self.payee_of(ctx, party, once, found, false).await?,
                Err(Fault::Own(TransferError::ReceiverNotReachable { .. })) => {
                    let TransferReceiver::Phone(phone) = receiver else {
                        return Err(self.unreachable());
                    };
                    let phone = phone.reveal_for(&Looking);
                    let claim = self.claim_plan(party, once, source, phone, request.amount);
                    return claim.await;
                }
                Err(fault) => return Err(fault),
            },
        };
        if !target.payee.usable() {
            return Err(TransferError::PayeeNotUsable.into());
        }
        let mut plan = self.route(ctx, party, source, &target, request).await?;
        plan.looked_up = self.looked_up(&target).await?;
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
        if plan.ask.destination.kind == "bank_account" {
            let terms = (plan.ask.movement_type.as_str(), plan.ask.amount);
            self.complete(party, terms, &check).await?;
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
                counter: None,
                own: false,
                network_reference: None,
                movement_type: movement_type.to_owned(),
                source: source.end,
                destination,
                amount,
            },
            received,
            payee: Some(target.payee.id.clone()),
            check: None,
            next_batch,
            claim: None,
            remit: None,
            looked_up: true,
        })
    }

    /// Instant where the bank and the amount allow it and the customer has it on, otherwise
    /// the next batch with its day.
    pub(crate) async fn to_bank(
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
        let day = bank.next_batch.ok_or_else(unbuilt)?;
        Instant::parse(&format!("{day}T00:00:00.000Z")).map_err(|_| Fault::Damaged("date"))?;
        Ok(("bank_transfer_out", Some(day)))
    }

    pub(crate) async fn ask_movement(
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

    /// Asks for the quote. Where the terms were not accepted, a payment to the own account at a
    /// bank stays possible: the customer has typed the own name for it, and the bank has not
    /// said another one (`CNS-031`).
    async fn ask_begun(
        &self,
        admitted: &Admitted<op::Prepare>,
        once: &Once,
        party: &str,
        plan: &mut Plan,
    ) -> Result<Quoted, Fault> {
        let refused = match self.ask_movement(admitted, once, plan).await {
            Err(Fault::Passed(refused)) if terms_open(&refused) => refused,
            other => return other,
        };
        let to_bank = plan.ask.destination.kind == "bank_account";
        let check = plan
            .check
            .as_ref()
            .filter(|check| to_bank && !plan.ask.own && !needs_confirmation(check.result));
        let typed = match check {
            Some(check) => self.typed_name(check).await?,
            None => None,
        };
        let same = match &typed {
            Some(name) => self.outside.compare_name(party, name).await,
            None => Ok(Checked::NotOffered),
        };
        if !matches!(same, Ok(Checked::Match(_))) {
            return Err(Fault::Passed(refused));
        }
        plan.ask.own = true;
        self.ask_movement(admitted, once, plan).await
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
        self.boundaries
            .step_boundary(Boundary::new(NAME, "record", Moment::BeforeChange));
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
            warnings: if matches!(&*plan.ask.movement_type, "claim_transfer" | "remit_out") {
                vec![code("name_not_checked")?]
            } else {
                warnings(plan)?
            },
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
    pub(crate) async fn replay(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Prepare>,
        (once, first): (&Once, &str),
        counter: Option<Seat>,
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
                counter,
                own: first.get("own").and_then(Value::as_bool) == Some(true),
                network_reference: text("network").map(str::to_owned),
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
            claim: None,
            remit: None,
            looked_up: first.get("looked_up").and_then(Value::as_bool) == Some(true),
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

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test may stop at a broken answer")]

    use kit_money::{Currency, Money};

    use super::{Source, own, wallet_end};
    use crate::TransferError;
    use crate::fault::Fault;
    use crate::ports::Wallet;

    fn wallet(currency: &str, may_receive: bool) -> Wallet {
        Wallet {
            wallet_id: "wal_2".to_owned(),
            owner: "pty_1".to_owned(),
            number: "100000000002".to_owned(),
            currency: Currency::parse(currency).unwrap(),
            may_receive,
        }
    }

    // Verifies: TRF-022, TRF-029.
    #[test]
    fn own_money_moves_or_is_exchanged_and_a_wallet_that_may_not_receive_gets_nothing() {
        let amount = Money::new(Currency::parse("ETB").unwrap(), 500);
        let from = |id: &str| Source {
            end: wallet_end(id),
        };
        for (currency, kind) in [("ETB", "own_transfer"), ("USD", "fx_conversion")] {
            let plan = own(from("wal_1"), &wallet(currency, true), amount);
            let plan = plan.map_err(|_| "a plan").unwrap();
            assert_eq!(plan.ask.movement_type, kind);
            assert_eq!(plan.received, wallet(currency, true).currency);
            assert!(plan.payee.is_none() && plan.check.is_none());
        }
        assert!(own(from("wal_2"), &wallet("ETB", true), amount).is_err());
        assert!(matches!(
            own(from("wal_1"), &wallet("ETB", false), amount),
            Err(Fault::Own(TransferError::PayeeNotUsable))
        ));
    }
}
