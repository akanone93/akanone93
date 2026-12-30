// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A hold that is placed while a deletion or a retention claim runs (`CNS-063`).

use core::time::Duration;
use std::sync::atomic::{AtomicUsize, Ordering};

use consent::{Action, Answer, Holders, Item};
use kit_ids::{Instant, PartyId};
use tokio::sync::Notify;

use crate::deletion::{asked, closed, prepared};
use crate::retention::Store;
use crate::retention::{place, publish, rules};
use crate::world::World;
use kit_contract::testing::PERSON;

/// Tells when the first call of a deletion runs, and keeps it running for a moment.
struct Interrupted<'h> {
    store: &'h Store,
    begun: Notify,
    /// Calls that have ended.
    ended: AtomicUsize,
}

impl Interrupted<'_> {
    async fn meet(&self, done: bool) -> bool {
        if self.ended.load(Ordering::SeqCst) == 0 {
            self.begun.notify_one();
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        self.ended.fetch_add(1, Ordering::SeqCst);
        done
    }

    /// Places a hold while the first call runs; the calls that had ended at its answer.
    async fn hold_meanwhile(&self, world: &World) -> usize {
        self.begun.notified().await;
        place(world, PERSON, &[]).await;
        self.ended.load(Ordering::SeqCst)
    }
}

impl Holders for Interrupted<'_> {
    fn modules(&self, category: &str) -> Vec<String> {
        self.store.modules(category)
    }
    fn due<'a>(
        &'a self,
        module: &'a str,
        category: &'a str,
        before: Instant,
        after: Option<&'a str>,
        limit: u32,
    ) -> Answer<'a, Option<Vec<Item>>> {
        self.store.due(module, category, before, after, limit)
    }
    fn delete_party<'a>(
        &'a self,
        module: &'a str,
        party: PartyId,
        keep: &'a [String],
    ) -> Answer<'a, bool> {
        Box::pin(async move {
            let done = self.store.delete_party(module, party, keep).await;
            self.meet(done).await
        })
    }
    fn erase_party(&self, party: PartyId) -> Answer<'_, bool> {
        self.store.erase_party(party)
    }
    fn delete_media(&self, party: PartyId) -> Answer<'_, bool> {
        self.store.delete_media(party)
    }
    fn act<'a>(
        &'a self,
        module: &'a str,
        category: &'a str,
        action: Action,
        item: &'a str,
    ) -> Answer<'a, bool> {
        Box::pin(async move {
            let done = self.store.act(module, category, action, item).await;
            self.meet(done).await
        })
    }
}

#[tokio::test]
async fn a_hold_placed_in_the_middle_of_a_page_stops_what_is_not_yet_acted_on() {
    let world = World::new().await;
    world.facts.claim.store(2, Ordering::SeqCst);
    assert!(publish(&world, rules()).await);
    let store = Store::new(&world);
    for id in ["a", "b", "c", "d", "e"] {
        store.put("messages", id, &[PERSON], 31);
    }
    let holders = Interrupted {
        store: &store,
        begun: Notify::new(),
        ended: AtomicUsize::new(0),
    };
    let mut context = world.context();
    // Verifies: CNS-063.
    let (done, at_answer) = tokio::join!(
        world.module.retain(&mut context, &holders),
        holders.hold_meanwhile(&world),
    );
    done.unwrap();
    // The answer of the hold came after the calls that ran, and none followed it.
    assert_eq!((at_answer, holders.ended.load(Ordering::SeqCst)), (2, 2));
    // The two of the first claim were called before the hold; no call follows it.
    assert_eq!(store.acted(), ["a", "b"]);
    assert_eq!(
        world.db.ask(
            "SELECT string_agg(item_id || outcome, ',' ORDER BY item_id) FROM consent.run_item"
        ),
        "adone,bdone,cheld,dheld,eheld"
    );
    assert_eq!(world.db.ask("SELECT state FROM consent.run"), "finished");
}

// Verifies: CNS-063.
#[tokio::test]
async fn a_hold_placed_while_a_deletion_runs_stops_it_at_its_next_step() {
    let (world, store) = prepared().await;
    asked(&world).await;
    closed(&world).await;
    let holders = Interrupted {
        store: &store,
        begun: Notify::new(),
        ended: AtomicUsize::new(0),
    };
    let _ = world.db.ask(
        "ALTER TABLE consent.deletion DISABLE TRIGGER ALL;
            UPDATE consent.deletion SET tried_at = NULL;
            ALTER TABLE consent.deletion ENABLE TRIGGER ALL",
    );
    let mut context = world.context();
    let (done, at_answer) = tokio::join!(
        world.module.erase(&mut context, &holders),
        holders.hold_meanwhile(&world),
    );
    done.unwrap();
    assert_eq!((at_answer, holders.ended.load(Ordering::SeqCst)), (1, 1));
}

/// A module whose call never answers for what is called `a`; it tells when that call runs.
struct Silent<'h> {
    store: &'h Store,
    begun: Notify,
}

impl Holders for Silent<'_> {
    fn modules(&self, category: &str) -> Vec<String> {
        self.store.modules(category)
    }
    fn due<'a>(
        &'a self,
        module: &'a str,
        category: &'a str,
        before: Instant,
        after: Option<&'a str>,
        limit: u32,
    ) -> Answer<'a, Option<Vec<Item>>> {
        self.store.due(module, category, before, after, limit)
    }
    fn delete_party<'a>(&'a self, _: &'a str, _: PartyId, _: &'a [String]) -> Answer<'a, bool> {
        Box::pin(async {
            self.begun.notify_one();
            core::future::pending().await
        })
    }
    fn erase_party(&self, party: PartyId) -> Answer<'_, bool> {
        self.store.erase_party(party)
    }
    fn delete_media(&self, party: PartyId) -> Answer<'_, bool> {
        self.store.delete_media(party)
    }
    fn act<'a>(
        &'a self,
        module: &'a str,
        category: &'a str,
        action: Action,
        item: &'a str,
    ) -> Answer<'a, bool> {
        Box::pin(async move {
            if item == "a" {
                self.begun.notify_one();
                core::future::pending::<()>().await;
            }
            self.store.act(module, category, action, item).await
        })
    }
}

impl Silent<'_> {
    /// Places a hold while the silent call runs, and waits for its answer no longer than 8 s.
    async fn hold_meanwhile(&self, world: &World) {
        self.begun.notified().await;
        let placed = tokio::time::timeout(Duration::from_secs(8), place(world, PERSON, &[]));
        assert!(placed.await.is_ok(), "the hold waited longer");
    }
}

// Verifies: CNS-063.
#[tokio::test]
async fn a_claim_gives_up_a_call_that_never_answers_and_the_hold_is_placed() {
    let world = World::new().await;
    assert!(publish(&world, rules()).await);
    let store = Store::new(&world);
    for id in ["a", "b"] {
        store.put("messages", id, &[PERSON], 31);
    }
    let holders = Silent {
        store: &store,
        begun: Notify::new(),
    };
    let mut context = world.context();
    let (done, ()) = tokio::join!(
        world.module.retain(&mut context, &holders),
        holders.hold_meanwhile(&world),
    );
    done.unwrap();
    assert_eq!(store.acted(), ["b"]);
    assert_eq!(
        world.db.ask(
            "SELECT string_agg(item_id || outcome, ',' ORDER BY item_id) FROM consent.run_item"
        ),
        "afailed,bdone"
    );
}

// Verifies: CNS-063.
#[tokio::test]
async fn a_deletion_step_that_never_answers_is_not_done_and_the_hold_is_placed() {
    let (world, store) = prepared().await;
    asked(&world).await;
    closed(&world).await;
    let holders = Silent {
        store: &store,
        begun: Notify::new(),
    };
    let _ = world.db.ask(
        "ALTER TABLE consent.deletion DISABLE TRIGGER ALL;
            UPDATE consent.deletion SET tried_at = NULL;
            ALTER TABLE consent.deletion ENABLE TRIGGER ALL",
    );
    let mut context = world.context();
    let (done, ()) = tokio::join!(
        world.module.erase(&mut context, &holders),
        holders.hold_meanwhile(&world),
    );
    done.unwrap();
    assert_eq!(
        world.db.ask(
            "SELECT string_agg(DISTINCT state, ',') FROM consent.erase_step
             WHERE step IN ('rest', 'unneeded')"
        ),
        "failed"
    );
}
