// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Services of other modules that somebody pays in cash at an outlet: bills and airtime by
//! `payments`, and a transfer to somebody without a wallet by `transfers` (AGT-081, AGT-082,
//! W-0037). The module that owns the service asks with the pass of whoever stands there. First
//! it learns whether the outlet may serve and which float pays; with the quote of `movement`
//! the service is recorded, for the drawer, the limits of the assistant and the receipt.

use kit_contract::{Admitted, Caller, Channel, Module, PersonalText, Principal, Token};
use kit_db::{At, Cause, Context};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::{MovementId, PartyId, QuoteId};
use kit_money::Money;

use crate::cash::Record;
use crate::change::change;
use crate::core::{Need, Outlet, Use, person};
use crate::fault::{DAMAGED, Fault};
use crate::once::Once;
use crate::queries::{OutletShown, ServiceWaits};
use crate::{
    AgentError, AgentModule, AgentServedQuote, Answer, Counter, CustomerBy, Kind, Outside, Quote,
    ServeFromFloatRequest, ServeFromFloatResponse, Unanswered, Values, op,
};

/// The module that owns a service, and the word under which it is recorded.
const fn owner(service: Kind) -> Option<(Module, &'static str)> {
    match service {
        Kind::Bills => Some((Module::Payments, "bill")),
        Kind::Airtime => Some((Module::Payments, "airtime")),
        Kind::ClaimTransfer => Some((Module::Transfers, "claim_transfer")),
        _ => None,
    }
}

/// Whoever serves may ask whether the outlet may. Only the module that owns the service asks for
/// them, and only it has a quote recorded.
fn may_ask(principal: &Principal, owner: Module, records: bool) -> bool {
    if principal.caller() == Caller::Agent {
        return !records;
    }
    principal.calling_module() == Some(owner)
        && principal.person_role() == Some(Caller::Agent)
        && principal.person_channel() == Some(Channel::App)
}

fn minor(money: Money, values: &Values, least: i64) -> Result<i64, Fault> {
    let units = money.minor_units();
    if money.currency().code() != values.currency || units < least {
        return Err(GeneralError::InvalidRequest { field: "amount" }.into());
    }
    Ok(units)
}

impl<O: Outside> AgentModule<O> {
    pub(crate) async fn serve(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ServeFromFloat>,
        r: ServeFromFloatRequest,
    ) -> Result<ServeFromFloatResponse, Fault> {
        let principal = admitted.principal();
        let unknown = GeneralError::InvalidRequest { field: "service" };
        let (module, kind) = owner(r.service).ok_or(unknown)?;
        let asks = principal.calling_module();
        if asks.is_some_and(|asks| asks != module) {
            return Err(GeneralError::InvalidRequest { field: "service" }.into());
        }
        if !may_ask(principal, module, r.quote.is_some()) {
            return Err(GeneralError::NotAllowed.into());
        }
        let outlet = self
            .outlet_for(ctx, principal, r.outlet_id, Need::Right("cash"))
            .await?;
        let once = Once::of(admitted, &r)?;
        if let Some(found) = once.known(ctx).await? {
            return Ok(found);
        }
        let values = self.values().await?;
        self.counter(ctx, principal, &outlet, &r.fix, r.service, &values)
            .await?;
        let response = self.float_of_outlet(ctx, &outlet).await?;
        let record = match &r.quote {
            Some(quote) => {
                let actor = person(principal)?;
                let record = self.record_of(&r, kind, quote, &values).await?;
                let customer = self.receipt_to(ctx, actor, &r, &values).await?;
                Some(Record {
                    outlet: outlet.id.to_string(),
                    actor: Some(actor.to_string()),
                    customer,
                    ..record
                })
            }
            None => None,
        };
        let now = At(self.clock.now());
        let (record, response) = (&record, &response);
        change!(self, ctx, once, "agent.ServeFromFloat", tx => {
            if let Some(record) = record {
                record.store(tx, now).await?;
            }
            response.clone()
        })
    }

    async fn float_of_outlet(
        &self,
        ctx: &mut Context,
        outlet: &Outlet,
    ) -> Result<ServeFromFloatResponse, Fault> {
        let (number, name) = self.outlet_shown(ctx, &outlet.id.to_string()).await?;
        Ok(ServeFromFloatResponse {
            agent_party_id: outlet.agent,
            outlet_number: Token::parse(&number).map_err(|_| DAMAGED)?,
            outlet_name: PersonalText::new(name),
            float_wallet_id: outlet.float.ok_or(AgentError::FloatTooLow)?,
        })
    }

    /// The outlet as `movement` is told of it.
    pub(crate) async fn named(&self, ctx: &mut Context, outlet: &Outlet) -> Result<Counter, Fault> {
        let (number, name) = self.outlet_shown(ctx, &outlet.id.to_string()).await?;
        Ok(Counter {
            outlet: outlet.id,
            agent: outlet.agent,
            number,
            name,
        })
    }

    /// Number and public name of an outlet.
    pub(crate) async fn outlet_shown(
        &self,
        ctx: &mut Context,
        outlet: &str,
    ) -> Result<(String, String), Fault> {
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(
                    async move { Ok::<_, Fault>(tx.optional::<OutletShown>((outlet,)).await?) },
                )
            })
            .await?;
        found.ok_or(DAMAGED)
    }

    /// The service with its charges; the sender of a transfer is always recorded.
    async fn record_of(
        &self,
        r: &ServeFromFloatRequest,
        kind: &'static str,
        quote: &AgentServedQuote,
        values: &Values,
    ) -> Result<Record, Fault> {
        let sender = (
            r.sender_name.as_ref(),
            r.sender_document_type.as_ref(),
            r.sender_document_number.as_ref(),
        );
        let payer = match sender {
            (Some(name), Some(document), Some(number)) => {
                self.boundaries.step_boundary(Boundary::new(
                    "agent.ServeFromFloat",
                    "sender",
                    Moment::BeforeSending,
                ));
                let kept = self.outside.keep_payer(name, document.as_str(), number);
                Some(kept.await?)
            }
            (None, None, None) if r.service != Kind::ClaimTransfer => None,
            _ => {
                let field = "senderName";
                return Err(GeneralError::InvalidRequest { field }.into());
            }
        };
        Ok(Record {
            kind,
            outlet: String::new(),
            actor: None,
            customer: None,
            currency: values.currency.clone(),
            amount: minor(quote.amount, values, 1)?,
            quote: Quote {
                id: quote.quote_id.to_string(),
                fee_minor: minor(quote.fee, values, 0)?,
                tax_minor: minor(quote.tax, values, 0)?,
                commission_minor: 0,
                commission_tax_minor: 0,
            },
            own: false,
            own_limit: values.self_dealing_limit,
            stranger: false,
            identity: false,
            payer,
            offset: values.utc_offset_seconds,
        })
    }

    /// Who gets the receipt as a message. Whether the number has a wallet is never said: the
    /// outlet shows or prints the receipt in every case.
    async fn receipt_to(
        &self,
        ctx: &mut Context,
        actor: PartyId,
        r: &ServeFromFloatRequest,
        values: &Values,
    ) -> Result<Option<String>, Fault> {
        let Some(phone) = &r.receipt_phone else {
            return Ok(None);
        };
        let by = CustomerBy::Phone(phone.reveal_for(&Use));
        match self.find_customer(ctx, actor, by, values).await {
            Ok(found) => Ok(Some(found.party.to_string())),
            Err(Fault::Own(AgentError::CustomerCannotReceive)) => Ok(None),
            Err(other) => Err(other),
        }
    }

    /// Records that a transfer waits for its receiver, as `movement` says it: the sender has
    /// paid. A second time changes nothing.
    ///
    /// # Errors
    /// Where the database does not answer.
    pub async fn service_waits(
        &self,
        ctx: &mut Context,
        quote: QuoteId,
        movement: MovementId,
    ) -> Answer<()> {
        let (quote, movement) = (quote.to_string(), movement.to_string());
        let now = At(self.clock.now());
        self.boundaries.step_boundary(Boundary::new(
            "agent.ServiceWaits",
            "store",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("agent.ServiceEnded"), |tx| {
            let (quote, movement) = (&quote, &movement);
            Box::pin(async move {
                let params = (&**quote, &**movement, now);
                tx.optional::<ServiceWaits>(params).await?;
                Ok::<_, Fault>(())
            })
        })
        .await
        .map_err(|_| Unanswered)
    }
}
