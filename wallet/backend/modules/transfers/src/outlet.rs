// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A transfer that somebody without a wallet pays in cash at an outlet, for somebody without one
//! (AGT-082, W-0037): always a `claim_transfer` from the float of the outlet. Where the receiver
//! has a wallet, the outlet pays the cash in to it instead.

use core::future::Future;

use kit_contract::{Admitted, Caller, Halted};
use kit_db::Context;
use kit_flow::{Boundary, Moment};
use kit_ids::{OutletId, PartyId, QuoteId, WalletId};
use kit_money::Money;

use crate::fault::{Fault, invalid, not_found};
use crate::once::Once;
use crate::prepare::{NAME, Source, wallet_end};
use crate::quoted::marker;
use crate::receiver::Looking;
use crate::{
    Outside, PrepareRequest, PrepareResponse, TransferCounter, TransferError, TransferModule,
    TransferQuote, TransferReceiver, TransferSource, op,
};

/// What is asked of the outlet at which somebody pays in cash.
pub struct ServeAsk {
    /// The outlet, its place and the sender, as the request names them.
    pub counter: TransferCounter,
    /// The quote to record; without one the outlet is only checked.
    pub quote: Option<Served>,
}

/// A quoted service, with the charges that whoever pays bears.
pub struct Served {
    /// The quote.
    pub quote_id: QuoteId,
    /// The amount without the charges.
    pub amount: Money,
    /// The fees.
    pub fee: Money,
    /// The taxes.
    pub tax: Money,
}

/// An outlet that serves, and the float that pays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seat {
    /// The outlet.
    pub outlet: OutletId,
    /// The agent to whom the float belongs.
    pub agent: PartyId,
    /// The number of the outlet.
    pub number: String,
    /// Its public name.
    pub name: String,
    /// The float.
    pub float: WalletId,
}

/// `agents`: the outlets at which somebody pays in cash (AGT-082).
pub trait Outlets: Send + Sync {
    /// `agent.ServeFromFloat` for the person of this call. The same key with the same ask gives
    /// the same answer.
    fn serve(
        &self,
        key: [u8; 16],
        ask: &ServeAsk,
    ) -> impl Future<Output = Result<Seat, Halted>> + Send;
}

/// What a request of an outlet may name: a receiver by number, the source and the amount.
fn plain(request: &PrepareRequest) -> Result<&kit_contract::PersonalText, Fault> {
    let more = request.name.is_some()
        || request.accepted_check_id.is_some()
        || request.route.is_some()
        || request.request_id.is_some()
        || request.return_of.is_some()
        || request.abroad.is_some()
        || request.link_code.is_some();
    match &request.receiver {
        Some(TransferReceiver::Phone(phone)) if !more => Ok(phone),
        _ => Err(invalid("receiver")),
    }
}

impl<O: Outside> TransferModule<O> {
    pub(crate) async fn quote_at_outlet(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Prepare>,
        request: PrepareRequest,
    ) -> Result<PrepareResponse, Fault> {
        let principal = admitted.principal();
        if principal.caller() != Caller::Agent || principal.acting_for().is_some() {
            return Err(not_found());
        }
        let counter = request.counter.as_ref().ok_or(invalid("counter"))?;
        let phone = plain(&request)?;
        if request.amount.minor_units() <= 0 {
            return Err(invalid("amount"));
        }
        let once = Once::of(&self.keys, admitted, &request)?;
        let seat = self.seat(&once, counter, None).await?;
        if request.source != TransferSource::WalletId(seat.float) {
            return Err(invalid("source"));
        }
        if let Some(first) = self.begin(ctx, &once, NAME).await? {
            return self
                .again_at_outlet(ctx, admitted, (&once, &first), (counter, seat))
                .await;
        }
        let party = seat.agent.to_string();
        let receiver = TransferReceiver::Phone(phone.clone());
        match self.find(ctx, &party, &receiver).await {
            Err(Fault::Own(TransferError::ReceiverNotReachable { .. })) => {}
            Err(fault) => return Err(fault),
            Ok(_) => return Err(invalid("receiver")),
        }
        let source = Source {
            end: wallet_end(&seat.float.to_string()),
        };
        let phone = phone.reveal_for(&Looking);
        let mut plan = self
            .claim_plan(&party, &once, source, phone, request.amount)
            .await?;
        plan.ask.counter = Some(seat.clone());
        let quoted = self.ask_movement(admitted, &once, &plan).await?;
        self.record(ctx, &party, &plan, &quoted.quote).await?;
        if let Some(claim) = &plan.claim {
            let quote = quoted.quote.quote_id.to_string();
            self.record_claim(ctx, &quote, claim).await?;
        }
        let served = served(&quoted.quote)?;
        self.seat(&once, counter, Some(served)).await?;
        let mark = marker(&plan, &quoted.quote.quote_id.to_string());
        let kept = self.end(ctx, &once, NAME, mark.clone()).await?;
        if kept != mark {
            return self
                .again_at_outlet(ctx, admitted, (&once, &kept), (counter, seat))
                .await;
        }
        self.respond(&plan, quoted.quote).await
    }

    async fn again_at_outlet(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Prepare>,
        (once, first): (&Once, &str),
        (counter, seat): (&TransferCounter, Seat),
    ) -> Result<PrepareResponse, Fault> {
        let answer = self
            .replay(ctx, admitted, (once, first), Some(seat))
            .await?;
        let served = served(&answer.quote)?;
        self.seat(once, counter, Some(served)).await?;
        Ok(answer)
    }

    /// The outlet that serves. With a quote the service is recorded there before anybody sees
    /// the quote: what no outlet has recorded is not offered.
    async fn seat(
        &self,
        once: &Once,
        counter: &TransferCounter,
        quote: Option<Served>,
    ) -> Result<Seat, Fault> {
        let step = if quote.is_some() { "served" } else { "outlet" };
        let counter = counter.clone();
        self.boundaries
            .step_boundary(Boundary::new(NAME, step, Moment::BeforeSending));
        let key = once.derive(&self.keys, step);
        let ask = ServeAsk { counter, quote };
        Ok(self.outside.serve(key, &ask).await?)
    }
}

/// The charges of a quote that the sender bears.
fn served(quote: &TransferQuote) -> Result<Served, Fault> {
    let none = Money::new(quote.amount.currency(), 0);
    let (mut fee, mut tax) = (none, none);
    for charge in quote
        .charges
        .iter()
        .filter(|c| c.payer.as_str() == "source")
    {
        let sum = if charge.tax { &mut tax } else { &mut fee };
        let added = sum.checked_add(charge.amount);
        *sum = added.map_err(|_| Fault::Damaged("charges"))?;
    }
    Ok(Served {
        quote_id: quote.quote_id,
        amount: quote.amount,
        fee,
        tax,
    })
}
