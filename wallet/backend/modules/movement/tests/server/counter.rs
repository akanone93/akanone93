// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Services at the counter of an agent: the float of an outlet moves with an outlet that a module
//! has named and with nothing else, and the movement says whose money it was and who stood there.

use kit_contract::{
    Admitted, Assurance, Call, Caller, Channel, Device, EntityRef, Hash, Module, PersonalText,
    Principal, Session, Token,
};
use kit_ids::{CellId, Instant, OutletId, OutsideAccountId, PartyId, WalletId};
use movement::{
    Class, Fault, Movement, MovementAgent, MovementAmountMode, MovementCounter, MovementEndpoint,
    MovementEndpointKind, MovementError, MovementQuote, Payee, QuoteRequest, op,
};
use wallets::{WalletKind, WalletPurpose};

use crate::sea::{Say, uuid};
use crate::world::{CELL, Person, World, code, etb, key, money};

/// An outlet with its float, the agent, and somebody who works there.
struct Outlet {
    id: OutletId,
    agent: PartyId,
    float: WalletId,
    clerk: Person,
}

impl Outlet {
    async fn new(world: &World, units: i64) -> Self {
        let id = OutletId::new(&*world.clock, &*world.random);
        let agent = world.person(0).await.party;
        let (kind, purpose) = (WalletKind::AgentFloat, WalletPurpose::Float);
        let owner = id.to_string();
        let float = world.wallet_of(agent, &owner, kind, purpose, etb()).await;
        if units > 0 {
            world.fund(float, units).await;
        }
        let clerk = world.person(50_000).await;
        Self {
            id,
            agent,
            float,
            clerk,
        }
    }

    fn named(&self) -> MovementAgent {
        MovementAgent {
            agent_party_id: self.agent,
            outlet: MovementCounter {
                outlet_id: self.id,
                outlet_number: Token::parse("20417").unwrap(),
                outlet_name: PersonalText::new("Corner shop".to_owned()),
            },
        }
    }
}

fn wallet(id: WalletId) -> MovementEndpoint {
    endpoint(MovementEndpointKind::Wallet, &id.to_string())
}

fn endpoint(kind: MovementEndpointKind, reference: &str) -> MovementEndpoint {
    MovementEndpoint {
        kind,
        reference: Some(EntityRef::parse(reference).unwrap()),
        account_id: None,
        account_code: None,
    }
}

fn request(
    kind: &str,
    (from, to): (WalletId, MovementEndpoint),
    units: i64,
    counter: Option<MovementAgent>,
) -> QuoteRequest {
    QuoteRequest {
        movement_type: code(kind),
        source: wallet(from),
        destination: to,
        amount_mode: MovementAmountMode::Send,
        amount: money(units),
        parts: Vec::new(),
        structured_reference: None,
        second_person: None,
        service_step: false,
        parent_id: None,
        relation: None,
        mandate: None,
        counter,
        counter_receiver: None,
    }
}

/// A quote that a module asks for with the pass of this person.
async fn asked(
    world: &World,
    by: Module,
    (role, who): (Caller, &Person),
    request: QuoteRequest,
) -> Result<MovementQuote, Fault> {
    #[expect(
        clippy::disallowed_methods,
        reason = "the test stands for the request layer"
    )]
    let session = Session::proven(
        who.session,
        who.party,
        Hash::parse(&"ab".repeat(32)).unwrap(),
    );
    let home = CellId::parse(CELL).unwrap();
    let principal = Principal::module(home, by, by.purposes()[0]).unwrap();
    let principal = principal.for_person(session, role, None).unwrap();
    let principal = principal.on_device(Device {
        id: who.device,
        assurance: Assurance::Al3,
    });
    let principal = principal.signed_in_at(Channel::App);
    let deadline = Instant::parse("2030-01-01T00:00:00.000Z").unwrap();
    let call = Call::new(principal, deadline).with_key(key(world.next()));
    let admitted = Admitted::<op::Quote>::check(&call).unwrap();
    let mut context = world.context();
    let answer = world.engine.quote(&mut context, &admitted, request).await?;
    Ok(answer.quote)
}

async fn submitted(
    world: &World,
    role: Caller,
    who: &Person,
    quote: &MovementQuote,
) -> Result<Movement, Fault> {
    let of_key = key(world.next());
    world.submit_as(role, who, quote, (of_key, true)).await
}

/// The lines of the journals of a movement: account code, side and amount.
fn journal(world: &World, of: &Movement) -> String {
    let id = uuid(of.movement_id);
    let lines = world.db.ask(&format!(
        "SELECT string_agg(a.code || ' ' || l.side || ' ' || l.amount, ', ' \
         ORDER BY a.code, l.side) FROM ledger.journal AS j \
         JOIN ledger.line AS l ON l.journal_id = j.id \
         JOIN ledger.account AS a ON a.id = l.account_id WHERE j.movement_id = '{id}'"
    ));
    lines.trim().to_owned()
}

/// An account outside of this party: a bill or a phone number.
fn outside(world: &World, of: PartyId, account: &str) -> OutsideAccountId {
    let id = OutsideAccountId::new(&*world.clock, &*world.random);
    let payee = Payee {
        account: account.to_owned(),
        name: "Power and light".to_owned(),
    };
    let sea = &world.outside.sea;
    for book in [&sea.billers, &sea.payees] {
        let owned = (of, payee.clone());
        book.lock().unwrap().insert(id.to_bytes(), owned);
    }
    id
}

fn is(answer: Result<MovementQuote, Fault>, wanted: &MovementError) {
    match answer {
        Err(Fault::Refused(error)) => assert_eq!(&error, wanted),
        other => panic!("{other:?} is not {wanted:?}"),
    }
}

// Verifies: AGT-050, MOV-072, MOV-090. Cash in moves the float of the outlet to the customer (S).
#[tokio::test(flavor = "multi_thread")]
async fn cash_in_fills_the_wallet_of_the_customer_from_the_float() {
    let world = World::new().await;
    let outlet = Outlet::new(&world, 80_000).await;
    let customer = world.person(0).await;
    let to = wallet(customer.wallet);
    let asks = request("cash_in", (outlet.float, to), 30_000, Some(outlet.named()));
    let clerk = (Caller::Agent, &outlet.clerk);
    let quote = asked(&world, Module::Agents, clerk, asks).await.unwrap();
    assert_eq!(quote.content.as_ref().unwrap().act.as_str(), "cash_in");
    let paid = submitted(&world, Caller::Agent, &outlet.clerk, &quote).await;
    let paid = paid.unwrap();
    assert_eq!(world.state_of(&paid), "completed");
    assert_eq!(
        journal(&world, &paid),
        "2000 credit 30000, 2100 debit 30000"
    );
    assert_eq!(world.available(outlet.float).await, 50_000);
    assert_eq!(world.available(customer.wallet).await, 30_000);
    assert_eq!(world.available(outlet.clerk.wallet).await, 50_000);
    // The movement is the agent's, and names who stood there and the outlet.
    assert_eq!(paid.counter, Some(outlet.named().outlet));
    assert_eq!(paid.initiator.party_id, Some(outlet.clerk.party));
    let owner = paid.initiator.acting_for.unwrap().to_string();
    assert_eq!(owner, outlet.agent.to_string());
}

// Verifies: AGT-060, MOV-072, MOV-110. Cash out is the customer's, who sees the outlet (S).
#[tokio::test(flavor = "multi_thread")]
async fn cash_out_moves_the_money_of_the_customer_to_the_float() {
    let world = World::new().await;
    let outlet = Outlet::new(&world, 0).await;
    let customer = world.person(50_000).await;
    let named = Some(outlet.named());
    let asks = request(
        "cash_out",
        (customer.wallet, wallet(outlet.float)),
        20_000,
        named,
    );
    let person = (Caller::Customer, &customer);
    let quote = asked(&world, Module::Agents, person, asks).await.unwrap();
    let content = quote.content.as_ref().unwrap();
    assert_eq!(content.act.as_str(), "cash_out");
    let shown = crate::canonical::canonical(&quote);
    assert!(
        shown.contains("20417") && shown.contains("Corner shop"),
        "{shown}"
    );
    let paid = submitted(&world, Caller::Customer, &customer, &quote).await;
    let paid = paid.unwrap();
    assert_eq!(world.state_of(&paid), "completed");
    assert_eq!(
        journal(&world, &paid),
        "2000 debit 20575, 2100 credit 20000, 2500.service credit 75, 4000 credit 500"
    );
    assert_eq!(world.available(outlet.float).await, 20_000);
    assert_eq!(paid.counter, Some(outlet.named().outlet));
    assert_eq!(paid.initiator.acting_for, None);
}

// Verifies: AGT-036, MOV-072 (S).
#[tokio::test(flavor = "multi_thread")]
async fn float_goes_from_one_outlet_to_another() {
    let world = World::new().await;
    let (here, there) = (
        Outlet::new(&world, 40_000).await,
        Outlet::new(&world, 0).await,
    );
    let ends = (here.float, wallet(there.float));
    let mut asks = request("float_transfer", ends, 15_000, Some(here.named()));
    let clerk = (Caller::Agent, &here.clerk);
    // Without the other outlet it is refused, and with one whose float it is not.
    let refused = asked(&world, Module::Agents, clerk, asks.clone()).await;
    is(refused, &MovementError::TypeNotAvailable);
    asks.counter_receiver = Some(here.named());
    let refused = asked(&world, Module::Agents, clerk, asks.clone()).await;
    is(refused, &MovementError::DestinationNotUsable);
    asks.counter_receiver = Some(there.named());
    let quote = asked(&world, Module::Agents, clerk, asks).await.unwrap();
    assert_eq!(quote.content.as_ref().unwrap().act.as_str(), "float_send");
    let paid = submitted(&world, Caller::Agent, &here.clerk, &quote).await;
    let paid = paid.unwrap();
    assert_eq!(
        journal(&world, &paid),
        "2100 credit 15000, 2100 debit 15000"
    );
    assert_eq!(world.available(here.float).await, 25_000);
    assert_eq!(world.available(there.float).await, 15_000);
}

// Verifies: AGT-081, MOV-020. A bill for cash is paid from the float, and comes back to it (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_bill_is_paid_from_the_float_and_comes_back_if_it_fails() {
    let world = World::new().await;
    let outlet = Outlet::new(&world, 60_000).await;
    let account = outside(&world, outlet.agent, "POWER 4471-22").to_string();
    let clerk = (Caller::Agent, &outlet.clerk);
    let pay = async || {
        let to = endpoint(MovementEndpointKind::Biller, &account);
        let named = Some(outlet.named());
        let asks = request("bill_payment", (outlet.float, to), 10_000, named);
        let quote = asked(&world, Module::Payments, clerk, asks).await.unwrap();
        let paid = submitted(&world, Caller::Agent, &outlet.clerk, &quote).await;
        paid.unwrap()
    };
    let sea = &world.outside.sea;
    sea.send_says
        .lock()
        .unwrap()
        .push_back(Say::Is(Class::Refused));
    let failed = pay().await;
    assert_eq!(world.state_of(&failed), "failed");
    assert_eq!(world.available(outlet.float).await, 60_000);
    let paid = pay().await;
    assert_eq!(paid.counter, Some(outlet.named().outlet));
    assert_eq!(world.available(outlet.float).await, 49_425);
    sea.ask_says.lock().unwrap().push_back(Say::Is(Class::Done));
    world.at("2026-03-10T09:05:00.000Z");
    world.work().await;
    assert_eq!(
        journal(&world, &paid),
        "2100 debit 10575, 2410 credit 10000, 2500.service credit 75, 4000 credit 500"
    );
}

// Verifies: AGT-050, AGT-081, MOV-110. What does not name its own outlet moves no float (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_float_moves_with_its_own_outlet_and_a_module_only() {
    let world = World::new().await;
    let (outlet, other) = (
        Outlet::new(&world, 60_000).await,
        Outlet::new(&world, 60_000).await,
    );
    let customer = world.person(50_000).await;
    let to = || wallet(customer.wallet);
    let clerk = (Caller::Agent, &outlet.clerk);
    let (gone, kept) = (
        MovementError::TypeNotAvailable,
        MovementError::SourceNotUsable,
    );
    let named = || Some(outlet.named());

    // Nobody but the module that owns the service, for its own types, in the role of the service.
    let cash = || request("cash_in", (outlet.float, to()), 1_000, named());
    for module in [Module::Payments, Module::Transfers, Module::Cards] {
        is(asked(&world, module, clerk, cash()).await, &gone);
    }
    let person = (Caller::Customer, &outlet.clerk);
    is(asked(&world, Module::Agents, person, cash()).await, &gone);
    for kind in [
        "p2p_transfer",
        "own_transfer",
        "merchant_payment",
        "claim_transfer",
    ] {
        let asks = request(kind, (outlet.float, to()), 1_000, named());
        is(asked(&world, Module::Agents, clerk, asks).await, &gone);
    }
    // No outlet, the outlet of somebody else, another agent, and a wallet that is no float.
    let bare = request("cash_in", (outlet.float, to()), 1_000, None);
    is(asked(&world, Module::Agents, clerk, bare).await, &gone);
    let foreign = request("cash_in", (other.float, to()), 1_000, named());
    is(asked(&world, Module::Agents, clerk, foreign).await, &kept);
    let mut wrong = outlet.named();
    wrong.agent_party_id = other.agent;
    let wrong = request("cash_in", (outlet.float, to()), 1_000, Some(wrong));
    is(asked(&world, Module::Agents, clerk, wrong).await, &kept);
    let own = request("cash_in", (outlet.clerk.wallet, to()), 1_000, named());
    is(asked(&world, Module::Agents, clerk, own).await, &kept);
    // Cash in into a float, and cash out into a wallet that is none.
    let into = (outlet.float, wallet(other.float));
    let into = request("cash_in", into, 1_000, named());
    let refused = asked(&world, Module::Agents, clerk, into).await;
    is(refused, &MovementError::DestinationNotUsable);
    let someone = world.person(0).await;
    let out = (customer.wallet, wallet(someone.wallet));
    let out = request("cash_out", out, 1_000, named());
    let refused = asked(&world, Module::Agents, (Caller::Customer, &customer), out).await;
    is(refused, &MovementError::DestinationNotUsable);
    // More than the float holds.
    let much = request("cash_in", (outlet.float, to()), 60_001, named());
    let refused = asked(&world, Module::Agents, clerk, much).await;
    assert!(matches!(refused, Err(Fault::Wallet(_))), "{refused:?}");
    assert_eq!(world.number("SELECT count(*) FROM movement.counter"), 0);
}

// Verifies: AGT-050, MOV-110, WAL-011. A person alone names no outlet and reaches no float (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_person_alone_reaches_no_float() {
    let world = World::new().await;
    let outlet = Outlet::new(&world, 60_000).await;
    let customer = world.person(50_000).await;
    // The agent, in the own name, and a customer who pays into a float.
    let agent = Person {
        party: outlet.agent,
        session: outlet.clerk.session,
        device: outlet.clerk.device,
        wallet: outlet.float,
    };
    let refused = world.quote(&agent, customer.wallet, 1_000).await;
    is(refused, &MovementError::SourceNotUsable);
    let refused = world.quote(&customer, outlet.float, 1_000).await;
    is(refused, &MovementError::DestinationNotUsable);
    for role in [Caller::Customer, Caller::Agent] {
        let ends = (outlet.float, wallet(customer.wallet));
        let asks = request("cash_in", ends, 1_000, Some(outlet.named()));
        let of_key = key(world.next());
        let admitted = world.admitted_as::<op::Quote>(role, &outlet.clerk, None, of_key);
        let admitted = admitted.unwrap();
        let mut context = world.context();
        let refused = world.engine.quote(&mut context, &admitted, asks);
        is(
            refused.await.map(|one| one.quote),
            &MovementError::TypeNotAvailable,
        );
    }
}

// Verifies: AGT-050, MOV-110. Only who has asked at the counter confirms (S).
#[tokio::test(flavor = "multi_thread")]
async fn only_who_stood_at_the_counter_submits() {
    let world = World::new().await;
    let outlet = Outlet::new(&world, 60_000).await;
    let customer = world.person(50_000).await;
    let ends = (outlet.float, wallet(customer.wallet));
    let asks = request("cash_in", ends, 5_000, Some(outlet.named()));
    let clerk = (Caller::Agent, &outlet.clerk);
    let quote = asked(&world, Module::Agents, clerk, asks).await.unwrap();
    let second = world.person(0).await;
    for (role, who) in [
        (Caller::Agent, &second),
        (Caller::Agent, &customer),
        (Caller::Customer, &customer),
        (Caller::Customer, &outlet.clerk),
    ] {
        assert!(
            submitted(&world, role, who, &quote).await.is_err(),
            "{role:?}"
        );
    }
    // In the role of an agent nothing else is submitted either.
    let plain = world.quote(&customer, second.wallet, 1_000).await.unwrap();
    let refused = submitted(&world, Caller::Agent, &customer, &plain).await;
    assert!(refused.is_err());
    assert_eq!(world.number("SELECT count(*) FROM movement.movement"), 0);
    // A repeat answers the same movement.
    let of_key = key(world.next());
    let first = world.submit_as(Caller::Agent, &outlet.clerk, &quote, (of_key.clone(), true));
    let first = first.await.unwrap().movement_id;
    let again = world.submit_as(Caller::Agent, &outlet.clerk, &quote, (of_key, true));
    assert_eq!(again.await.unwrap().movement_id, first);
    assert_eq!(world.available(outlet.float).await, 55_000);
}

// Verifies: AGT-050, MOV-110. The role of the module writes no counter of its own (S).
#[tokio::test(flavor = "multi_thread")]
async fn the_database_keeps_the_counter() {
    let world = World::new().await;
    let outlet = Outlet::new(&world, 60_000).await;
    let customer = world.person(50_000).await;
    let other = world.person(0).await;
    let plain = world.quote(&customer, other.wallet, 1_000).await.unwrap();
    let ends = (outlet.float, wallet(customer.wallet));
    let asks = request("cash_in", ends, 5_000, Some(outlet.named()));
    let clerk = (Caller::Agent, &outlet.clerk);
    let cash = asked(&world, Module::Agents, clerk, asks).await.unwrap();
    let put = |quote: &MovementQuote, receiving: bool, agent: PartyId| {
        let quote = quote
            .quote_id
            .to_bytes()
            .map(|byte| format!("{byte:02x}"))
            .concat();
        let (actor, id) = (outlet.clerk.party, outlet.id);
        format!(
            "SELECT movement.put_counter('{quote}', {receiving}, '{actor}', '{agent}', '{id}', \
             '1', 'Shop')"
        )
    };
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'movement.Test', \
        decode(repeat('01', 16), 'hex'), sha256('r'), 'test', NULL, NULL)";
    let (delete, update) = (
        "DELETE FROM movement.counter".to_owned(),
        "UPDATE movement.counter SET outlet_number = '2'".to_owned(),
    );
    for (change, why) in [
        (put(&plain, false, customer.party), "no counter"),
        (put(&cash, false, outlet.agent), "duplicate key"),
        (put(&cash, true, customer.party), "no counter"),
        (put(&cash, false, customer.party), "no counter"),
        (delete, "denied"),
        (update, "denied"),
    ] {
        let role = "SET ROLE movement_write";
        let all = ["BEGIN", cause, role, change.as_str(), "COMMIT"];
        let refused = world.db.psql("engine", &all).unwrap_err();
        assert!(refused.contains(why), "{change}: {refused}");
    }
    assert_eq!(world.number("SELECT count(*) FROM movement.counter"), 1);
}
