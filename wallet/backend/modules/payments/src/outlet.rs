// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Bills and airtime that somebody pays in cash at an outlet (AGT-081, W-0037): the float of the
//! outlet pays, the payment belongs to the agent, and `agents` records the service.

use core::future::Future;

use kit_contract::{Admitted, Caller, Declared, Halted};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{OutletId, PartyId, QuoteId, WalletId};
use kit_money::Money;

use crate::fault::{Fault, invalid, not_found};
use crate::module::customer;
use crate::once::Once;
use crate::{Outside, PaymentCounter, PaymentModule, PaymentQuote, PaymentSource};

/// What is asked of the outlet at which somebody pays in cash.
pub struct ServeAsk {
    /// The outlet, its place and who pays, as the request names them.
    pub counter: PaymentCounter,
    /// Whether airtime is bought, and not a bill paid.
    pub airtime: bool,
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

/// `agents`: the outlets at which somebody pays in cash (AGT-081, AGT-082).
pub trait Outlets: Send + Sync {
    /// `agent.ServeFromFloat` for the person of this call. The same key with the same ask gives
    /// the same answer.
    fn serve(
        &self,
        key: [u8; 16],
        ask: &ServeAsk,
    ) -> impl Future<Output = Result<Seat, Halted>> + Send;
}

/// Who buys: the party to whom the payment belongs, and the person who asks.
pub(crate) struct Buyer {
    pub(crate) person: String,
    pub(crate) party: String,
    pub(crate) seat: Option<Seat>,
}

/// The person of a check before a payment: the customer, or whoever serves at an outlet.
pub(crate) fn asker<D: Declared>(admitted: &Admitted<D>) -> Result<String, Fault> {
    let principal = admitted.principal();
    if principal.caller() != Caller::Agent {
        return customer(admitted);
    }
    if principal.acting_for().is_some() {
        return Err(not_found());
    }
    let session = admitted.evidence().session();
    let session = session.ok_or(Fault::General(GeneralError::NotAuthenticated))?;
    Ok(session.party().to_string())
}

impl<O: Outside> PaymentModule<O> {
    /// A customer buys with the own money. At an outlet the float pays, and only the one of the
    /// outlet that serves.
    pub(crate) async fn buyer<D: Declared>(
        &self,
        admitted: &Admitted<D>,
        once: &Once,
        (counter, airtime): (Option<&PaymentCounter>, bool),
        source: &PaymentSource,
    ) -> Result<Buyer, Fault> {
        let person = asker(admitted)?;
        let at_outlet = admitted.principal().caller() == Caller::Agent;
        let counter = match counter {
            Some(counter) if at_outlet => counter,
            None if !at_outlet => {
                return Ok(Buyer {
                    party: person.clone(),
                    person,
                    seat: None,
                });
            }
            _ => return Err(invalid("counter")),
        };
        let ask = ServeAsk {
            counter: counter.clone(),
            airtime,
            quote: None,
        };
        let key = once.derive(&self.keys, "outlet");
        let seat = self.outside.serve(key, &ask).await?;
        if *source != PaymentSource::WalletId(seat.float) {
            return Err(invalid("source"));
        }
        Ok(Buyer {
            person,
            party: seat.agent.to_string(),
            seat: Some(seat),
        })
    }

    /// Has the quoted service recorded at the outlet, before anybody sees the quote: what no
    /// outlet has recorded is not offered.
    pub(crate) async fn record_service(
        &self,
        once: &Once,
        (counter, airtime): (Option<&PaymentCounter>, bool),
        quote: &PaymentQuote,
    ) -> Result<(), Fault> {
        let Some(counter) = counter else {
            return Ok(());
        };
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
        let ask = ServeAsk {
            counter: counter.clone(),
            airtime,
            quote: Some(Served {
                quote_id: quote.quote_id,
                amount: quote.amount,
                fee,
                tax,
            }),
        };
        self.boundaries.step_boundary(Boundary::new(
            "payment.ServedAtOutlet",
            "agents",
            Moment::BeforeSending,
        ));
        let key = once.derive(&self.keys, "served");
        self.outside.serve(key, &ask).await?;
        Ok(())
    }
}
