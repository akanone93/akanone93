// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Services at the counter of an agent: cash in, cash out, and what the float of an outlet pays
//! for a customer who brings cash (AGT-050, AGT-060, AGT-081, AGT-082). The module that owns the
//! service has checked outlet, phone, hours, shift and right of the person with `agents` and
//! names the outlet; the engine takes that from a module only. The float belongs to the agent,
//! so the movement is the agent's, and it names the assistant who stood there. Nothing else ever
//! moves a float.

use kit_contract::{Admitted, Caller, Module, PersonalText, Token};
use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::{OutletId, PartyId, QuoteId, WalletId};
use kit_money::Money;

use crate::containers::Confirming;
use crate::content::is_name;
use crate::engine::{Asker, Customer, Engine, Fault, Receiver, row, wallet_of};
use crate::ports::WalletFacts;
use crate::queries::{CounterOf, CountersOf, PutCounter};
use crate::stored::Stored;
use crate::{MovementAgent, MovementCounter, MovementError, QuoteRequest, QuoteResponse, op};

const QUOTE: &str = "movement.Quote";

/// Cash that a customer brings to an outlet.
pub(crate) const CASH_IN: &str = "cash_in";
/// Cash that an outlet gives to a customer.
pub(crate) const CASH_OUT: &str = "cash_out";
/// Float of one outlet for another one.
pub(crate) const FLOAT_TRANSFER: &str = "float_transfer";

/// What each module may ask for at a counter.
const ASKS: [(Module, &[&str]); 3] = [
    (Module::Agents, &[CASH_IN, CASH_OUT, FLOAT_TRANSFER]),
    (
        Module::Payments,
        &["bill_payment", "prepaid_purchase", "airtime_purchase"],
    ),
    (Module::Transfers, &[crate::engine::CLAIM]),
];

/// The counter of one movement or quote.
#[derive(Clone, Debug)]
pub(crate) struct Counter {
    /// Who stood there: the agent, an assistant, or the customer who takes cash out.
    pub(crate) actor: PartyId,
    /// The outlet that serves.
    pub(crate) here: Outlet,
    /// The outlet that gets float from it.
    pub(crate) there: Option<Outlet>,
}

/// An outlet and the agent to whom its float belongs.
#[derive(Clone, Debug)]
pub(crate) struct Outlet {
    pub(crate) agent: PartyId,
    pub(crate) shown: MovementCounter,
}

impl Outlet {
    fn asked(agent: &MovementAgent) -> Result<Self, Fault> {
        let outlet = Self {
            agent: agent.agent_party_id,
            shown: agent.outlet.clone(),
        };
        if is_name(&outlet.name()) && is_name(&outlet.number()) {
            Ok(outlet)
        } else {
            Err(Fault::invalid("counter"))
        }
    }

    /// As the content and the receipt name the outlet.
    pub(crate) fn name(&self) -> String {
        let name = self.shown.outlet_name.reveal_for(&Confirming);
        name.clone()
    }

    pub(crate) fn number(&self) -> String {
        self.shown.outlet_number.as_str().to_owned()
    }
}

impl Counter {
    /// The counter of this movement as the database holds it.
    pub(crate) fn of(
        movement: RowId,
        all: &[<CountersOf as kit_db::Query>::Row],
    ) -> Result<Option<Self>, Fault> {
        let damaged = || Fault::Damaged("counter");
        let party = |text: &str| PartyId::parse(text).map_err(|_| damaged());
        let (mut actor, mut here, mut there) = (None, None, None);
        for (_, receiving, person, agent, outlet, number, name) in
            all.iter().filter(|one| one.0 == movement)
        {
            let found = Outlet {
                agent: party(agent)?,
                shown: MovementCounter {
                    outlet_id: OutletId::parse(outlet).map_err(|_| damaged())?,
                    outlet_number: Token::parse(number).map_err(|_| damaged())?,
                    outlet_name: PersonalText::new(name.clone()),
                },
            };
            if *receiving {
                there = Some(found);
            } else {
                actor = Some(party(person)?);
                here = Some(found);
            }
        }
        Ok(match (actor, here) {
            (Some(actor), Some(here)) => Some(Self { actor, here, there }),
            _ => None,
        })
    }

    /// The outlet whose float gets the money of this type.
    pub(crate) fn receives(&self, movement_type: &str) -> Option<&Outlet> {
        match movement_type {
            CASH_OUT => Some(&self.here),
            FLOAT_TRANSFER => self.there.as_ref(),
            _ => None,
        }
    }

    /// The outlet whose float pays for this type.
    pub(crate) fn pays(&self, movement_type: &str) -> Option<&Outlet> {
        (movement_type != CASH_OUT).then_some(&self.here)
    }

    fn all(&self) -> impl Iterator<Item = (bool, &Outlet)> {
        let there = self.there.iter().map(|outlet| (true, outlet));
        core::iter::once((false, &self.here)).chain(there)
    }
}

/// Whether this type exists only at a counter.
pub(crate) fn at_counter_only(movement_type: &str) -> bool {
    matches!(movement_type, CASH_IN | CASH_OUT | FLOAT_TRANSFER)
}

/// Whether the destination of this type is a float.
pub(crate) fn into_float(movement_type: &str) -> bool {
    matches!(movement_type, CASH_OUT | FLOAT_TRANSFER)
}

/// Whether the source of this type at a counter is a float.
pub(crate) fn from_float(movement_type: &str) -> bool {
    movement_type != CASH_OUT
}

/// Whether this module asks for this type at a counter.
fn asks(module: Module, movement_type: &str) -> bool {
    let known = ASKS.iter().find(|(owner, _)| *owner == module);
    known.is_some_and(|(_, types)| types.contains(&movement_type))
}

impl Engine {
    /// `movement.Quote` for a service at a counter. The pass is that of the person who stands
    /// there; whose money it is, the float says.
    ///
    /// # Errors
    /// As [`Engine::quote`]; `TypeNotAvailable` for a person who asks alone, and for a module
    /// or a type that has no counter.
    pub(crate) async fn quote_at_counter(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Quote>,
        (request, here): (&QuoteRequest, &MovementAgent),
    ) -> Result<QuoteResponse, Fault> {
        let refused = || Fault::from(MovementError::TypeNotAvailable);
        let kind = request.movement_type.as_str();
        let module = admitted.principal().calling_module();
        let module = module.filter(|module| asks(*module, kind));
        let receiving = request.counter_receiver.as_ref();
        if module.is_none()
            || request.mandate.is_some()
            || request.second_person.is_some()
            || receiving.is_some() != (kind == FLOAT_TRANSFER)
        {
            return Err(refused());
        }
        let role = if from_float(kind) {
            Caller::Agent
        } else {
            Caller::Customer
        };
        let person = Customer::signed(admitted, role)?;
        let counter = Counter {
            actor: person.party,
            here: Outlet::asked(here)?,
            there: receiving.map(Outlet::asked).transpose()?,
        };
        let ends = [&request.source, &request.destination];
        let named = ends.iter().filter_map(|end| wallet_of(end, "source").ok());
        let named: Vec<_> = named.collect();
        let agents: Vec<PartyId> = counter.all().map(|(_, outlet)| outlet.agent).collect();
        let directory = &self.parts.directory;
        directory.learn(ctx, QUOTE, &named).await?;
        directory.learn_agents(ctx, QUOTE, &agents).await?;
        let mut asker = if from_float(kind) {
            asker_of(&person, counter.here.agent)
        } else {
            person.asker()
        };
        asker.counter = Some(counter);
        let asker = &asker;
        let boundary = Boundary::new(QUOTE, "counter", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        ctx.transaction_boxed(Cause::operation(QUOTE), |tx| {
            Box::pin(self.quote_in(tx, asker, request, None))
        })
        .await
    }

    /// Keeps the outlets of a quote.
    pub(crate) async fn keep_counter(
        tx: &mut Tx<'_>,
        asker: &Asker,
        quote: RowId,
    ) -> Result<(), Fault> {
        let Some(counter) = &asker.counter else {
            return Ok(());
        };
        let served_by = counter.actor.to_string();
        for (receiving, outlet) in counter.all() {
            let (agent, id) = (outlet.agent.to_string(), outlet.shown.outlet_id.to_string());
            let (number, name) = (outlet.number(), outlet.name());
            let values = (
                quote,
                receiving,
                served_by.as_str(),
                agent.as_str(),
                id.as_str(),
                number.as_str(),
                name.as_str(),
            );
            tx.optional::<PutCounter>(values).await?;
        }
        Ok(())
    }

    /// Has the directory ask about the agents whose floats this quote moves.
    pub(crate) async fn learn_counter(
        &self,
        ctx: &mut Context,
        quote: QuoteId,
        purpose: &str,
    ) -> Result<(), Fault> {
        let found = Self::counter_of(ctx, quote).await?;
        let agents = found.iter().map(|(_, _, agent)| PartyId::parse(agent));
        let agents = agents.collect::<Result<Vec<_>, _>>();
        let agents = agents.map_err(|_| Fault::Damaged("party"))?;
        if !agents.is_empty() {
            let directory = &self.parts.directory;
            directory.learn_agents(ctx, purpose, &agents).await?;
        }
        Ok(())
    }

    async fn counter_of(
        ctx: &mut Context,
        quote: QuoteId,
    ) -> Result<Vec<<CounterOf as kit_db::Query>::Row>, Fault> {
        let asked = (row(quote.to_bytes()),);
        ctx.read_boxed(|rx| Box::pin(async move { Ok(rx.all::<CounterOf>(asked).await?) }))
            .await
    }

    /// The float of this outlet, which pays or is paid. That the wallet is the float of exactly
    /// this outlet is what the own database says, never the caller.
    pub(crate) async fn float(
        &self,
        tx: &mut Tx<'_>,
        (wallet, outlet): (WalletId, &Outlet),
        out: bool,
    ) -> Result<(Money, WalletFacts), Fault> {
        let refused = || crate::engine::unusable(out);
        let found = self.parts.wallets.outlet_of(tx, wallet).await?;
        if found != Some(outlet.shown.outlet_id) {
            return Err(refused());
        }
        let balance = self.parts.wallets.balance(tx, wallet).await?;
        if crate::engine::blocked(&balance, out) {
            return Err(refused());
        }
        let limits = self.parts.directory.agent(tx, wallet, outlet.agent);
        let facts = WalletFacts {
            owner: outlet.agent,
            number: outlet.number(),
            name: outlet.name(),
            holders: vec![outlet.agent],
            all_sign: false,
            limits: limits.await?.ok_or_else(refused)?,
        };
        Ok((balance.available, facts))
    }

    /// The receiver of a stored movement between wallets, as its content names it.
    pub(crate) async fn receiver_of(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
    ) -> Result<Receiver, Fault> {
        let wallet = crate::stored::wallet(stored.destination)?;
        let kind = stored.movement.movement_type.as_str();
        let outlet = stored.counter.as_ref().and_then(|one| one.receives(kind));
        let found = match outlet {
            Some(outlet) => Some(self.float(tx, (wallet, outlet), false).await?.1),
            None => self.parts.directory.wallet(tx, wallet).await?,
        };
        let found = found.ok_or(MovementError::DestinationNotUsable)?;
        Ok(crate::approval::receiver(found))
    }

    /// For whom a person in the role of an agent submits: only the quote that this person has
    /// asked for at a counter, for the agent whose float it is.
    ///
    /// # Errors
    /// `TypeNotAvailable` for every other quote.
    pub(crate) async fn submitting_agent(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::Submit>,
        quote: QuoteId,
    ) -> Result<Asker, Fault> {
        if admitted.principal().calling_module().is_some() {
            return Err(MovementError::TypeNotAvailable.into());
        }
        let person = Customer::signed(admitted, Caller::Agent)?;
        let found = Self::counter_of(ctx, quote).await?;
        let me = person.party.to_string();
        let mine = found.iter().find(|one| !one.0 && one.1 == me);
        let (_, _, owner) = mine.ok_or(MovementError::TypeNotAvailable)?;
        let owner = PartyId::parse(owner).map_err(|_| Fault::Damaged("party"))?;
        Ok(asker_of(&person, owner))
    }
}

/// A person who acts with the float of this agent.
fn asker_of(person: &Customer, agent: PartyId) -> Asker {
    Asker {
        // A key names one intention of one person for one agent.
        principal: format!("counter:{}:{agent}", person.party),
        party: agent,
        ..person.asker()
    }
}
