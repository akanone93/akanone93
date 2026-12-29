// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program of a payment: `movement` over the real `ledger`, `wallets` and limits, from the
//! quote to the completed movement and its event. The engine registers no boundary through the
//! kit, so the proxy takes each commit and this program each call to another part as one.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use kit_contract::Hash;
use kit_db::{DbError, Tx, Work};
use kit_ids::{
    BusinessZone, CellId, ClosingTime, DeviceId, Instant, PartyId, QuoteId, SessionId, WalletId,
};
use kit_money::{Currency, Money};
use movement::{
    Configuration, Directory, Ends, EndsPage, Engine, ExecutionDay, Fault, NoAnswer, Parts, Rules,
    Screened, Screening, SubmitRequest, WalletFacts, op,
};
use pricing_limits::PricingLimits;
use wallets::NativeProvider;

use crate::judge::Line;
use crate::outside::Outside;
use crate::store::Store;
use crate::world::{CELL, Person, World, key};

pub(crate) const DAILY: i64 = 100_000_000;
const AMOUNT: i64 = 1_000;

/// The other parts, each call announced to the judge before it is made.
struct Announced {
    inner: Arc<Outside>,
    line: Arc<Line>,
}

impl Announced {
    fn call(&self, what: &str) {
        self.line.ask(&format!("hit call to {what}"));
    }
}

impl Configuration for Announced {
    fn rules(&self, movement_type: &str, currency: Currency) -> Option<Rules> {
        self.call("configuration.rules");
        self.inner.rules(movement_type, currency)
    }

    fn execution_day(
        &self,
        movement_type: &str,
        currency: Currency,
        now: Instant,
    ) -> Option<ExecutionDay> {
        self.call("configuration.execution_day");
        self.inner.execution_day(movement_type, currency, now)
    }

    fn submit_wait_ms(&self) -> u64 {
        self.inner.submit_wait_ms()
    }
}

impl Directory for Announced {
    fn wallet<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        wallet: WalletId,
    ) -> Work<'t, Option<WalletFacts>, DbError> {
        self.call("directory.wallet");
        self.inner.wallet(tx, wallet)
    }
}

impl Screening for Announced {
    fn screen<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        source: PartyId,
        destination: PartyId,
        amount: Money,
    ) -> Work<'t, Screened, DbError> {
        self.call("screening.screen");
        self.inner.screen(tx, source, destination, amount)
    }

    fn risk_hint<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        source: PartyId,
        destination: PartyId,
    ) -> Work<'t, Option<String>, DbError> {
        self.call("screening.risk_hint");
        self.inner.risk_hint(tx, source, destination)
    }
}

impl Ends for Announced {
    fn since<'a>(&'a self, after: Option<&'a str>) -> Work<'a, EndsPage, NoAnswer> {
        self.call("ends.since");
        self.inner.since(after)
    }
}

/// The engine of the world with its other parts announced.
fn engine(world: &World, line: &Arc<Line>) -> Engine {
    let announced = Arc::new(Announced {
        inner: world.outside.clone(),
        line: line.clone(),
    });
    Engine::new(Parts {
        wallets: world.wallets.clone(),
        provider: NativeProvider::new(world.wallets.clone(), world.database.clone()),
        cell: CellId::parse(CELL).unwrap(),
        zone: BusinessZone::parse("Africa/Addis_Ababa").unwrap(),
        closing: ClosingTime::parse("00:00").unwrap(),
        pricing: PricingLimits::new(world.clock.clone()),
        configuration: announced.clone(),
        directory: announced.clone(),
        screening: announced.clone(),
        ends: announced,
        pins: world.outside.clone(),
        guard: world.outside.clone(),
        clock: world.clock.clone(),
        random: world.random.clone(),
    })
}

fn person(world: &World, words: &str, nth: u32) -> Person {
    // A client keeps its session and its phone across a stop of the server.
    let [party, wallet, session, device] = words.split(',').collect::<Vec<_>>()[..] else {
        panic!("{words}")
    };
    let person = Person {
        party: PartyId::parse(party).unwrap(),
        session: SessionId::parse(session).unwrap(),
        device: DeviceId::parse(device).unwrap(),
        wallet: WalletId::parse(wallet).unwrap(),
    };
    world.record(person.party, person.wallet, nth);
    person
}

/// What the client keeps of a quote across a stop: its ID, the approved hash and the act.
type Quoted = (QuoteId, Hash, String);

struct Client {
    world: World,
    line: Arc<Line>,
    alice: Person,
    bob: Person,
    quoted: Option<Quoted>,
}

impl Client {
    /// One attempt: the recovery after a stop, then the request, repeated with its key.
    async fn attempt(&mut self, recovering: bool) -> Result<(), Fault> {
        let mut context = self.world.context();
        if recovering {
            let engine = &self.world.engine;
            engine.resume(&mut context, i64::MAX / 2, 10).await?;
            // The recovery alone finishes what was stored (MOV-061).
            let open = "SELECT count(*) FROM movement.movement WHERE state NOT IN \
                        ('completed', 'refused', 'cancelled', 'expired')";
            assert_eq!(self.world.db.ask(open).trim(), "0", "left open");
        }
        if self.quoted.is_none() {
            let quote = self.world.quote(&self.alice, self.bob.wallet, AMOUNT);
            let quote = quote.await?;
            let (hash, act) = self.world.seen(&quote);
            let said = format!("{} {} {act}", quote.quote_id, hash.as_str());
            self.line.ask(&format!("said {said}"));
            self.quoted = Some((quote.quote_id, hash, act));
        }
        let (quote_id, hash, act) = self.quoted.clone().unwrap();
        let approval = Some((&hash, act.as_str()));
        let admitted = self
            .world
            .admitted::<op::Submit>(&self.alice, approval, key(7));
        let request = SubmitRequest {
            quote_id,
            proofs: Vec::new(),
            confirm_duplicate: true,
            note_ref: None,
        };
        let engine = &self.world.engine;
        engine
            .submit(&mut context, &admitted.unwrap(), request)
            .await?;
        Ok(())
    }
}

/// The orders: ports, the database and its server, the two people, which start it is and, after
/// a quote, what the client has kept of it.
pub(crate) async fn child(orders: &[&str]) {
    let [
        control,
        port,
        container,
        database,
        alice,
        bob,
        start,
        rest @ ..,
    ] = orders
    else {
        panic!("{orders:?}")
    };
    let start: u32 = start.parse().unwrap();
    let line = Line::to(control);
    let store = Store::Shared {
        container: (*container).to_owned(),
        name: (*database).to_owned(),
        port: port.parse().unwrap(),
    };
    let (mut world, _) = World::over(store, u64::from(1_000 + start));
    world.ruled(DAILY);
    world.keys.store(10_000 * (start + 1), Ordering::SeqCst);
    world.engine = engine(&world, &line);
    let (alice, bob) = (person(&world, alice, 1), person(&world, bob, 2));
    let quoted = match rest {
        [id, hash, act] => Some((
            QuoteId::parse(id).unwrap(),
            Hash::parse(hash).unwrap(),
            (*act).to_owned(),
        )),
        _ => None,
    };
    let mut client = Client {
        world,
        line: line.clone(),
        alice,
        bob,
        quoted,
    };
    for attempt in 0..5 {
        match client.attempt(start > 0 || attempt > 0).await {
            Ok(()) => return,
            Err(fault) => eprintln!("attempt {attempt}: {fault:?}"),
        }
        line.ask("failed");
    }
    panic!("the payment did not end");
}
