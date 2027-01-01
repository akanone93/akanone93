// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The answer to a request, and what movement tells about its payment (TRF-062). The database
//! lets one quote of a request be in preparation at a time.

use kit_contract::Admitted;
use kit_contract::PersonalText;
use kit_db::{Cause, Context, Digest, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, PartyId};
use kit_money::{Currency, Money};

use crate::acting::{Touches, wallet_of};
use crate::fault::{Fault, invalid, not_found};
use crate::module::TransferModule;
use crate::once::Once;
use crate::ports::{Outside, QuoteAsk};
use crate::prepare::wallet_end;
use crate::queries::LinkView;
use crate::queries::{Block, CloseRequest, HoldRequest, RequestMoved, RequestParty};
use crate::quoted::verify;
use crate::receiver::Looking;
use crate::records::code;
use crate::requests::link_hash;
use crate::requests::{refused, request_id, view_row};
use crate::row::Row;
use crate::run_ports::Standing;
use crate::{
    AnswerRequestRequest, AnswerRequestResponse, TransferAnswer, TransferError, TransferEvent,
    TransferQuote, TransferRefusal, TransferRequestAnswered, op,
};

/// Where the money of a request goes.
pub(crate) enum Pays {
    /// The wallet of the requester.
    Wallet(String),
    /// The account that the network named: its stored reference, the reference of the
    /// request and the keyed hash of the account.
    Network {
        account: String,
        reference: String,
        hash: String,
    },
}

/// A request that a payer may pay now.
pub(crate) struct Payable {
    id: String,
    pub(crate) pays: Pays,
    amount: Option<i64>,
    currency: String,
}

impl Payable {
    fn of(row: &Row, pays: Pays) -> Result<Self, Fault> {
        Ok(Self {
            id: row.text("id")?.to_owned(),
            pays,
            amount: row.number("amount").ok(),
            currency: row.text("currency")?.to_owned(),
        })
    }

    /// That this payment is the one that was asked for.
    pub(crate) fn fits(&self, ask: &QuoteAsk) -> Result<(), Fault> {
        let named = match &self.pays {
            Pays::Wallet(wallet) => {
                ask.destination == wallet_end(wallet) && ask.network_reference.is_none()
            }
            Pays::Network { reference, .. } => {
                ask.movement_type == "instant_out"
                    && ask.destination.kind == "bank_account"
                    && ask.network_reference.as_ref() == Some(reference)
            }
        };
        if !named {
            return Err(invalid("receiver"));
        }
        let amount = ask.amount;
        if amount.currency().code() != self.currency
            || self.amount.is_some_and(|a| a != amount.minor_units())
        {
            return Err(invalid("amount"));
        }
        Ok(())
    }
}

/// Writes `transfer.requestAnswered`.
async fn answered(
    tx: &mut Tx<'_>,
    id: &str,
    answer: &str,
    movement: Option<&str>,
) -> Result<(), Fault> {
    let movement = movement.map(MovementId::parse).transpose();
    let asked = tx.optional::<RequestParty>((id,)).await?;
    let (asked,) = asked.ok_or(Fault::Damaged("request"))?;
    let asked = asked.as_deref().map(PartyId::parse).transpose();
    let event = TransferEvent::RequestAnswered(TransferRequestAnswered {
        party_id: asked.map_err(|_| Fault::Damaged("party"))?,
        request_id: request_id(id)?,
        answer: code(answer)?,
        movement_id: movement.map_err(|_| Fault::Damaged("movement"))?,
    });
    kit_events::write(tx, id, &event).await?;
    Ok(())
}

impl<O: Outside> TransferModule<O> {
    /// The request that this party is to pay. Where an old quote has run out without a word,
    /// movement is asked first, so that a late movement is not paid a second time.
    pub(crate) async fn payable(
        &self,
        ctx: &mut Context,
        party: &str,
        id: &str,
        link: Option<&PersonalText>,
    ) -> Result<Payable, Fault> {
        let row = self.asked_row(ctx, id, party, link).await?;
        if link.is_none() && row.maybe("payer") != Some(party) {
            return Err(not_found());
        }
        if row.text("state")? != "open" {
            return Err(TransferError::RequestNotOpen.into());
        }
        if row.maybe("movement").is_some() {
            return Err(TransferError::RequestBeingPaid.into());
        }
        if let Some(quote) = row.maybe("quote").filter(|_| row.flag("expired_quote")) {
            match self.outside.run_standing(quote).await? {
                Some(Standing::Completed(movement) | Standing::Open(movement)) => {
                    MovementId::parse(&movement).map_err(|_| Fault::Damaged("movement"))?;
                    self.move_request(ctx, quote, Some(&movement), false)
                        .await?;
                    return Err(TransferError::RequestBeingPaid.into());
                }
                Some(Standing::Refused | Standing::Unfunded) => {
                    self.move_request(ctx, quote, None, false).await?;
                }
                None => {}
            }
        }
        let pays = match row.maybe("wallet") {
            Some(wallet) => Pays::Wallet(wallet.to_owned()),
            None => self.network_terms(ctx, id, party).await?,
        };
        Payable::of(&row, pays)
    }

    /// The request as its payer reads it: by the code of its link where one is given.
    async fn asked_row(
        &self,
        ctx: &mut Context,
        id: &str,
        party: &str,
        link: Option<&PersonalText>,
    ) -> Result<Row, Fault> {
        let Some(link) = link else {
            return self.request_row(ctx, id, party).await;
        };
        let hash = link_hash(&self.keys, link.reveal_for(&Looking));
        let hash = Digest::new(hash);
        let row = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<LinkView>((id, hash, party))))
            .await?;
        Row::read(&row.ok_or_else(not_found)?.0)
    }

    /// Makes this quote the one payment in preparation (TRF-062).
    pub(crate) async fn hold(
        &self,
        ctx: &mut Context,
        asked: &Payable,
        quote: &TransferQuote,
    ) -> Result<(), Fault> {
        let id = asked.id.as_str();
        let (quote_id, expires) = (quote.quote_id.to_string(), quote.expires_at.to_string());
        let (quote_id, expires) = (quote_id.as_str(), expires.as_str());
        self.boundaries.step_boundary(Boundary::new(
            "transfer.HoldRequest",
            "hold",
            Moment::BeforeChange,
        ));
        let held = ctx
            .transaction_boxed(Cause::operation("transfer.HoldRequest"), |tx| {
                Box::pin(async move {
                    let held = tx.optional::<HoldRequest>((id, quote_id, expires)).await?;
                    Ok::<_, Fault>(held)
                })
            })
            .await?;
        match held.as_ref().map(|(word,)| word.as_str()) {
            Some("held") => Ok(()),
            other => Err(refused(other.unwrap_or_default())),
        }
    }

    async fn move_request(
        &self,
        ctx: &mut Context,
        quote: &str,
        movement: Option<&str>,
        completed: bool,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "transfer.MovementEvent",
            "move_request",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("transfer.MovementEvent"), |tx| {
            Box::pin(async move {
                let paid = tx
                    .optional::<RequestMoved>((quote, movement, completed))
                    .await?;
                match paid {
                    Some((id,)) if !id.is_empty() => answered(tx, &id, "paid", movement).await,
                    _ => Ok(()),
                }
            })
        })
        .await
    }

    /// What movement told about a quote, for the request that it pays.
    pub(crate) async fn request_moved(
        &self,
        ctx: &mut Context,
        quote: &str,
        movement: Option<&str>,
        completed: bool,
    ) -> Result<(), TransferRefusal> {
        Ok(self.move_request(ctx, quote, movement, completed).await?)
    }

    pub(crate) async fn answer_request_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerRequest>,
        request: AnswerRequestRequest,
    ) -> Result<AnswerRequestResponse, Fault> {
        let name = "transfer.AnswerRequest";
        let wallet = wallet_of(request.source.as_ref());
        let touches = Touches {
            wallet: wallet.as_deref(),
            amount: None,
        };
        let party = self.party_of(admitted, touches).await?;
        let once = Once::of(&self.keys, admitted, &request)?;
        // Each step can be repeated, so only the key and its content are noted.
        self.begin(ctx, &once, name).await?;
        let id = request.request_id.to_string();
        let quote = if request.answer == TransferAnswer::Pay {
            Some(self.pay(ctx, admitted, &once, &party, &request).await?)
        } else {
            let block = request.answer == TransferAnswer::DeclineAndBlock;
            self.decline(ctx, &party, &id, block).await?;
            None
        };
        let link = request.link_code.as_ref();
        let row = self.asked_row(ctx, &id, &party, link).await?;
        Ok(AnswerRequestResponse {
            request: self.request_shown(&row).await?,
            quote,
        })
    }

    async fn decline(
        &self,
        ctx: &mut Context,
        party: &str,
        id: &str,
        block: bool,
    ) -> Result<(), Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "transfer.AnswerRequest",
            "decline",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("transfer.AnswerRequest"), |tx| {
            Box::pin(async move {
                let word = tx.optional::<CloseRequest>((id, party, "declined")).await?;
                match word.as_ref().map(|(word,)| word.as_str()) {
                    Some("done") => answered(tx, id, "declined", None).await?,
                    Some("same") => {}
                    other => return Err(refused(other.unwrap_or_default())),
                }
                if block {
                    let row = view_row(tx, id, party).await?;
                    tx.run::<Block>((party, row.text("requester")?)).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// The quote that pays a request of a fixed amount. The payer approves it in movement.
    async fn pay(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::AnswerRequest>,
        once: &Once,
        party: &str,
        request: &AnswerRequestRequest,
    ) -> Result<TransferQuote, Fault> {
        let asked = self
            .payable(
                ctx,
                party,
                &request.request_id.to_string(),
                request.link_code.as_ref(),
            )
            .await?;
        // A request of an open amount is paid through Prepare, where the payer types it.
        let currency = Currency::parse(&asked.currency).map_err(|_| Fault::Damaged("currency"))?;
        let amount = Money::new(currency, asked.amount.ok_or(invalid("amount"))?);
        let source = request.source.as_ref().ok_or(invalid("source"))?;
        let source = self.source(party, source, amount).await?;
        let plan = self
            .asked_plan(ctx, once, party, source, &asked, amount)
            .await?;
        let key = once.derive(&self.keys, "quote");
        let quoted = self.outside.quote_answer(admitted, key, &plan.ask).await?;
        verify(&quoted, &plan)?;
        self.record(ctx, party, &plan, &quoted.quote).await?;
        self.hold(ctx, &asked, &quoted.quote).await?;
        Ok(quoted.quote)
    }
}
