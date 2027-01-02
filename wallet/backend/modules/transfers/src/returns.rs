// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money that goes back (TRF-070): only of a completed payment that this person received, and
//! together with every other return never more than that payment.

use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, QuoteId};
use kit_money::{Currency, Money};

use crate::fault::{Fault, invalid, not_found};
use crate::module::TransferModule;
use crate::once::Once;
use crate::ports::{Outside, QuoteAsk};
use crate::prepare::{Plan, Source, wallet_end};
use crate::queries::{Arrival, HoldReturn, ReturnMoved, StaleReturns};
use crate::receiver::Found;
use crate::row::Row;
use crate::run_ports::Standing;
use crate::{TransferError, TransferQuote};

/// A payment that was received, and what of it has not gone back.
pub(crate) struct Arrived {
    pub(crate) sender: String,
    pub(crate) wallet: String,
    pub(crate) left: Money,
}

impl<O: Outside> TransferModule<O> {
    /// A payment of somebody else to this person. Returns that ran out are settled first;
    /// `repeated` is a return quote that this call may get again.
    pub(crate) async fn returnable(
        &self,
        ctx: &mut Context,
        party: &str,
        movement: &str,
        repeated: &str,
    ) -> Result<Arrived, Fault> {
        self.settle_returns(ctx, movement).await?;
        let row = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<Arrival>((movement, party, repeated))))
            .await?;
        let row = Row::read(&row.ok_or_else(not_found)?.0)?;
        let currency = Currency::parse(row.text("currency")?);
        let currency = currency.map_err(|_| Fault::Damaged("currency"))?;
        Ok(Arrived {
            sender: row.text("sender")?.to_owned(),
            wallet: row.text("wallet")?.to_owned(),
            left: Money::new(currency, row.number("left")?),
        })
    }

    /// The way back to whoever sent this payment (TRF-070): into the wallet of that person
    /// that receives now, in the currency of the payment.
    pub(crate) async fn way_back(
        &self,
        ctx: &mut Context,
        party: &str,
        once: &Once,
        source: Source,
        movement: &str,
        amount: Money,
    ) -> Result<Plan, Fault> {
        let arrived = self.returnable(ctx, party, movement, "").await?;
        let person = self.outside.person(&arrived.sender).await?;
        let person = person.filter(|p| p.party_id == arrived.sender);
        let wallet = person.and_then(|p| p.wallet).filter(|w| {
            w.owner == arrived.sender && w.may_receive && w.currency == arrived.left.currency()
        });
        let wallet = wallet.ok_or(TransferError::PayeeNotUsable)?;
        self.wallet_plan(ctx, once, party, source, &wallet.wallet_id, amount)
            .await
    }

    /// A quote that ran out without a movement is asked about before its amount is free again.
    async fn settle_returns(&self, ctx: &mut Context, movement: &str) -> Result<(), Fault> {
        let stale = ctx
            .read_boxed(|rx| Box::pin(rx.all::<StaleReturns>((movement,))))
            .await?;
        for (quote,) in stale {
            match self.outside.run_standing(&quote).await? {
                Some(Standing::Completed(found) | Standing::Open(found)) => {
                    let quote = QuoteId::parse(&quote).map_err(|_| Fault::Damaged("quote"))?;
                    let found =
                        MovementId::parse(&found).map_err(|_| Fault::Damaged("movement"))?;
                    let linked = self.movement_created(ctx, quote, found).await;
                    linked.map_err(|_| Fault::Damaged("movement"))?;
                }
                Some(Standing::Refused | Standing::Unfunded) | None => {
                    self.return_moved(ctx, &quote, None).await?;
                }
            }
        }
        Ok(())
    }

    /// Counts a prepared return against what was received.
    pub(crate) async fn hold_return(
        &self,
        ctx: &mut Context,
        movement: &str,
        quote: &TransferQuote,
    ) -> Result<(), Fault> {
        let (quote_id, expires) = (quote.quote_id.to_string(), quote.expires_at.to_string());
        let (quote_id, expires) = (quote_id.as_str(), expires.as_str());
        self.boundaries.step_boundary(Boundary::new(
            "transfer.HoldReturn",
            "hold_return",
            Moment::BeforeChange,
        ));
        let held = ctx
            .transaction_boxed(Cause::operation("transfer.HoldReturn"), |tx| {
                Box::pin(async move {
                    let held = tx
                        .optional::<HoldReturn>((movement, quote_id, expires))
                        .await?;
                    Ok::<_, Fault>(held)
                })
            })
            .await?;
        match held.as_ref().map(|(word,)| word.as_str()) {
            Some("held") => Ok(()),
            Some("exceeds") => Err(TransferError::ReturnExceedsReceived.into()),
            _ => Err(invalid("receiver")),
        }
    }

    /// A payment into a named wallet that no name was typed for.
    pub(crate) async fn wallet_plan(
        &self,
        ctx: &mut Context,
        once: &Once,
        party: &str,
        source: Source,
        wallet_id: &str,
        amount: Money,
    ) -> Result<Plan, Fault> {
        let wallet = self.outside.by_id(wallet_id).await?;
        let wallet = wallet.filter(|w| w.wallet_id == wallet_id && w.may_receive);
        let wallet = wallet.ok_or(TransferError::PayeeNotUsable)?;
        let person = self.outside.person(&wallet.owner).await?;
        let name = person.map(|p| p.name);
        let found = Found::Wallet {
            wallet: wallet.clone(),
            name,
        };
        let target = self.payee_of(ctx, party, once, found, false).await?;
        if !target.payee.usable() {
            return Err(TransferError::PayeeNotUsable.into());
        }
        let check = self.check_without_name(ctx, party, once, &target).await?;
        let movement_type = if source.end.kind == "account" {
            "account_transfer"
        } else {
            "p2p_transfer"
        };
        Ok(Plan {
            ask: QuoteAsk {
                counter: None,
                own: true,
                network_reference: None,
                movement_type: movement_type.to_owned(),
                source: source.end,
                destination: wallet_end(wallet_id),
                amount,
            },
            received: wallet.currency,
            payee: Some(target.payee.id.clone()),
            check: Some(check),
            next_batch: None,
            claim: None,
            remit: None,
            looked_up: true,
        })
    }

    pub(crate) async fn return_moved(
        &self,
        ctx: &mut Context,
        quote: &str,
        movement: Option<&str>,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "transfer.MovementEvent",
            "return_moved",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("transfer.MovementEvent"), |tx| {
            Box::pin(async move {
                let recall = tx.optional::<ReturnMoved>((quote, movement)).await?;
                match recall {
                    Some((row,)) if !row.is_empty() => {
                        crate::recalls::changed(tx, &Row::read(&row)?).await
                    }
                    _ => Ok(()),
                }
            })
        })
        .await
    }
}
