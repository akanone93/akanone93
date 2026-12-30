// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A deletion between two modules: the program stops, a second program works on it, a dispute
//! opens (CNS-051 to 053).

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use consent::{Action, Answer, Holders, Item};
use kit_ids::{Instant, PartyId};

use crate::deletion::{asked, closed, prepared, state};
use crate::world::World;

/// What happens when this call comes for the first time.
#[derive(Clone, Copy)]
enum Then {
    /// The program stops; the call does nothing.
    Stop,
    /// A dispute opens while the module does its work.
    Dispute,
    /// The lease is over and a second program does all it can while this call runs.
    Second,
}

/// Two modules that hold data, and what has been asked of them and of the others.
struct Two {
    world: Arc<World>,
    asked: Mutex<Vec<String>>,
    then: Mutex<Option<(&'static str, Then)>>,
}

impl Two {
    async fn call(&self, what: String) -> bool {
        let then = self.then.lock().unwrap().take_if(|(at, _)| *at == what);
        assert!(!matches!(then, Some((_, Then::Stop))), "the program stops");
        self.asked.lock().unwrap().push(what);
        match then {
            Some((_, Then::Dispute)) => self.world.facts.money_open.store(true, Ordering::SeqCst),
            Some((_, Then::Second)) => erase(&self.world, self).await,
            _ => tokio::task::yield_now().await,
        }
        true
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.asked.lock().unwrap())
    }

    fn at(&self, what: &'static str, then: Then) {
        *self.then.lock().unwrap() = Some((what, then));
    }
}

impl Holders for Two {
    fn modules(&self, category: &str) -> Vec<String> {
        match category {
            "cases" => vec!["lending".to_owned()],
            "messages" => vec!["messages".to_owned()],
            _ => Vec::new(),
        }
    }
    fn due<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: Instant,
        _: Option<&'a str>,
        _: u32,
    ) -> Answer<'a, Option<Vec<Item>>> {
        Box::pin(async { None })
    }
    fn delete_party<'a>(
        &'a self,
        module: &'a str,
        _: PartyId,
        _: &'a [String],
    ) -> Answer<'a, bool> {
        Box::pin(self.call(module.to_owned()))
    }
    fn erase_party(&self, _: PartyId) -> Answer<'_, bool> {
        Box::pin(self.call("parties".to_owned()))
    }
    fn delete_media(&self, _: PartyId) -> Answer<'_, bool> {
        Box::pin(self.call("media".to_owned()))
    }
    fn act<'a>(&'a self, _: &'a str, _: &'a str, _: Action, _: &'a str) -> Answer<'a, bool> {
        Box::pin(async { false })
    }
}

async fn erase(world: &World, holders: &Two) {
    let mut context = world.context();
    world.module.erase(&mut context, holders).await.unwrap();
}

/// As time does: the lease of the program that worked on the deletion is over.
fn lease_ends(world: &World) {
    world.by_the_owner("deletion", "UPDATE consent.deletion SET tried_at = NULL");
}

/// A closed account whose deletion waits for its first program.
async fn waiting() -> (Arc<World>, Arc<Two>) {
    let (world, _) = prepared().await;
    asked(&world).await;
    assert_eq!(closed(&world).await, "");
    let world = Arc::new(world);
    let two = Arc::new(Two {
        world: world.clone(),
        asked: Mutex::default(),
        then: Mutex::default(),
    });
    (world, two)
}

fn last_period_ends(world: &World) {
    world.by_the_owner(
        "deletion",
        "UPDATE consent.deletion SET due_at = now(), tried_at = NULL",
    );
}

/// Starts a program that stops at a call, and says that it did stop.
async fn stopped(world: &Arc<World>, two: &Arc<Two>) {
    let (world, two) = (world.clone(), two.clone());
    let mut program = tokio::task::JoinSet::new();
    program.spawn(async move { erase(&world, &two).await });
    let ended = program.join_next().await.unwrap();
    assert!(ended.unwrap_err().is_panic());
}

#[tokio::test]
async fn a_program_that_stops_between_two_modules_goes_on_and_asks_nothing_twice() {
    let (world, two) = waiting().await;
    two.at("messages", Then::Stop);
    stopped(&world, &two).await;
    assert_eq!(two.take(), ["lending"]);
    // Until the lease ends nobody else takes it.
    erase(&world, &two).await;
    assert_eq!(two.take(), Vec::<String>::new());
    lease_ends(&world);
    // Verifies: CNS-052.
    erase(&world, &two).await;
    assert_eq!(two.take(), ["messages"]);
    assert_eq!(state(&world), "finishedfalse");

    last_period_ends(&world);
    two.at("media", Then::Stop);
    stopped(&world, &two).await;
    assert_eq!(two.take(), ["parties"]);
    lease_ends(&world);
    // Verifies: CNS-053.
    erase(&world, &two).await;
    assert_eq!(two.take(), ["media", "lending", "messages"]);
    assert_eq!(state(&world), "finishedtrue");
}

#[tokio::test(flavor = "multi_thread")]
async fn two_programs_at_once_ask_once_and_record_one_certificate() {
    let (world, two) = waiting().await;
    tokio::join!(erase(&world, &two), erase(&world, &two));
    let mut first = two.take();
    first.sort();
    assert_eq!(first, ["lending", "messages"]);

    // The second program takes over while the first still waits for a module: only the call
    // that is under way is made twice, and what the second did the first does not ask again.
    last_period_ends(&world);
    two.at("parties", Then::Second);
    // From here the lease is over as soon as it is given.
    let _ = world.db.ask(
        "CREATE FUNCTION consent.short_lease() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN NEW.tried_at := NULL; RETURN NEW; END $$;
         CREATE TRIGGER zz_lease BEFORE UPDATE OF tried_at ON consent.deletion
         FOR EACH ROW EXECUTE FUNCTION consent.short_lease()",
    );
    erase(&world, &two).await;
    // Verifies: CNS-053.
    assert_eq!(
        two.take(),
        ["parties", "parties", "media", "lending", "messages"]
    );
    assert_eq!(state(&world), "finishedtrue");
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM consent.kit_outbox WHERE kind = 'consent.dataErased.v1'"),
        "1"
    );
}

#[tokio::test]
async fn a_dispute_that_opens_between_two_modules_stops_the_deletion() {
    let (world, two) = waiting().await;
    two.at("lending", Then::Dispute);
    // Verifies: CNS-051.
    erase(&world, &two).await;
    assert_eq!(two.take(), ["lending"]);
    assert_eq!(state(&world), "runningfalse");
    lease_ends(&world);
    erase(&world, &two).await;
    assert_eq!(two.take(), Vec::<String>::new());
    world.facts.money_open.store(false, Ordering::SeqCst);
    lease_ends(&world);
    erase(&world, &two).await;
    assert_eq!(two.take(), ["messages"]);

    last_period_ends(&world);
    two.at("parties", Then::Dispute);
    erase(&world, &two).await;
    assert_eq!(two.take(), ["parties"]);
    assert_eq!(state(&world), "finishedfalse");
}
