// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Legal holds and the nightly job (CNS-060 to 065).

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use consent::{Action, Answer, CATEGORIES, ConsentApi, Holders, Item, RetentionRule, op};
use kit_contract::testing::{Ask, PERSON};
use kit_contract::{Admitted, Approval, Caller, Declared};
use kit_ids::{Clock, Instant, PartyId};
use serde_json::{Value, json};

use crate::world::{UNKNOWN, World, call, code, request};

pub(crate) const CASE: &str = "cas_01m8qedc00e008000000000001";

pub(crate) type Items = BTreeMap<(String, String), (Vec<String>, u64)>;

/// Modules that hold items; every one of them has `messages` and `location`.
pub(crate) struct Store {
    pub(crate) now: Instant,
    /// Items by category, with their subjects and the age in days.
    pub(crate) items: Mutex<Items>,
    pub(crate) acted: Mutex<Vec<String>>,
    pub(crate) broken: AtomicBool,
    pub(crate) silent: AtomicBool,
    /// What was asked of the modules for a deletion, and the module that does not answer.
    pub(crate) erased: Mutex<Vec<String>>,
    pub(crate) failing: Mutex<String>,
}

impl Store {
    pub(crate) fn new(world: &World) -> Self {
        Self {
            now: world.clock.now(),
            items: Mutex::default(),
            acted: Mutex::default(),
            broken: AtomicBool::new(false),
            silent: AtomicBool::new(false),
            erased: Mutex::default(),
            failing: Mutex::default(),
        }
    }

    pub(crate) fn put(&self, category: &str, id: &str, subjects: &[&str], days: u64) {
        let subjects = subjects.iter().map(|s| (*s).to_owned()).collect();
        let key = (category.to_owned(), id.to_owned());
        self.items.lock().unwrap().insert(key, (subjects, days));
    }

    fn note(&self, module: &str, what: &str) -> bool {
        let done = *self.failing.lock().unwrap() != module;
        if done {
            self.erased.lock().unwrap().push(what.to_owned());
        }
        done
    }

    pub(crate) fn asked(&self) -> Vec<String> {
        std::mem::take(&mut *self.erased.lock().unwrap())
    }

    fn acted(&self) -> Vec<String> {
        let mut acted = self.acted.lock().unwrap().clone();
        acted.sort();
        acted
    }
}

impl Holders for Store {
    fn modules(&self, category: &str) -> Vec<String> {
        match category {
            "messages" | "location" => vec!["messages".to_owned()],
            _ => Vec::new(),
        }
    }

    fn due<'a>(
        &'a self,
        _: &'a str,
        category: &'a str,
        _: Instant,
        after: Option<&'a str>,
        limit: u32,
    ) -> Answer<'a, Option<Vec<Item>>> {
        let items = self.items.lock().unwrap();
        // The holder lists everything, also what is not yet due: the database must decide.
        let found: Vec<Item> = items
            .iter()
            .filter(|((c, id), _)| c == category && after.is_none_or(|a| id.as_str() > a))
            .take(usize::try_from(limit).unwrap())
            .map(|((_, id), (subjects, days))| Item {
                id: id.clone(),
                subjects: subjects.clone(),
                started_at: kit_db::At(self.now)
                    .earlier(Duration::from_secs(days.saturating_mul(86_400)))
                    .0,
            })
            .collect();
        let silent = self.silent.load(Ordering::SeqCst);
        Box::pin(async move { (!silent).then_some(found) })
    }

    fn delete_party<'a>(
        &'a self,
        module: &'a str,
        _: PartyId,
        keep: &'a [String],
    ) -> Answer<'a, bool> {
        let done = self.note(module, &format!("{module} keep {}", keep.join("+")));
        Box::pin(async move { done })
    }

    fn erase_party(&self, _: PartyId) -> Answer<'_, bool> {
        let done = self.note("parties", "erase");
        Box::pin(async move { done })
    }

    fn delete_media(&self, _: PartyId) -> Answer<'_, bool> {
        let done = self.note("media", "media");
        Box::pin(async move { done })
    }

    fn act<'a>(
        &'a self,
        _: &'a str,
        category: &'a str,
        _: Action,
        item: &'a str,
    ) -> Answer<'a, bool> {
        let done = !self.broken.load(Ordering::SeqCst);
        if done {
            self.acted.lock().unwrap().push(item.to_owned());
            let key = (category.to_owned(), item.to_owned());
            self.items.lock().unwrap().remove(&key);
        }
        Box::pin(async move { done })
    }
}

/// A full set of rules of 30 days; `movements` are kept by law for ten years.
pub(crate) fn rules() -> Vec<RetentionRule> {
    CATEGORIES
        .iter()
        .map(|category| {
            let kept = *category == "movements";
            RetentionRule {
                category: (*category).to_owned(),
                period_days: Some(if kept { 3650 } else { 30 }),
                start_event: Some("made".to_owned()),
                action: Some(if kept {
                    Action::Anonymise
                } else {
                    Action::Delete
                }),
                law: kept.then(|| "retention_rule".to_owned()),
                minimum_days: if kept { 3650 } else { 0 },
            }
        })
        .collect()
}

pub(crate) async fn publish(world: &World, rules: Vec<RetentionRule>) -> bool {
    let module = world.module.clone();
    let mut context = world.context();
    context
        .transaction_boxed(kit_db::Cause::operation("consent.Test"), |tx| {
            let (module, rules) = (module.clone(), rules.clone());
            Box::pin(async move {
                let done = module.publish_retention(tx, &rules).await;
                done.map_err(|_| kit_db::DbError::Unavailable)
            })
        })
        .await
        .is_ok()
}

pub(crate) async fn retain(world: &World, store: &Store) {
    let mut context = world.context();
    world.module.retain(&mut context, store).await.unwrap();
}

fn hold(subject: &str, categories: &[&str]) -> Value {
    json!({"subjectRef": subject, "categories": categories,
        "allCategories": categories.is_empty(), "reason": "court order",
        "reviewOn": "2099-01-01"})
}

pub(crate) async fn place(world: &World, subject: &str, categories: &[&str]) -> String {
    let admitted = world.staff::<op::PlaceHold>(&[Approval::Permission, Approval::Reason]);
    let placed = call!(
        world,
        place_hold,
        op::PlaceHold,
        admitted,
        hold(subject, categories)
    );
    placed.unwrap().hold.id.as_str().to_owned()
}

#[tokio::test]
async fn a_hold_needs_a_known_subject_and_two_persons_to_lift() {
    let world = World::new().await;
    let asked = |value: Value| {
        (
            world.staff(&[Approval::Permission, Approval::Reason]),
            value,
        )
    };
    let mut past = hold(PERSON, &["movements"]);
    past["reviewOn"] = "2020-01-01".into();
    let mut none = hold(PERSON, &[]);
    none["allCategories"] = false.into();
    for (value, expected) in [
        (hold(UNKNOWN, &[]), "RECORD_NOT_FOUND"),
        (hold(PERSON, &["everything"]), "WLT-0002"),
        (none, "WLT-0002"),
        (past, "WLT-0002"),
    ] {
        let (who, sent) = asked(value);
        let refused = call!(world, place_hold, op::PlaceHold, who, sent);
        assert!(code(&refused).contains(expected), "{}", code(&refused));
    }
    let id = place(&world, PERSON, &["movements"]).await;
    let value = json!({"holdId": id, "reason": "ended"});
    // Verifies: CNS-064.
    let alone = Ask::new(op::LiftHold::OPERATION, Caller::Staff).unwrap();
    let alone = alone.showing(&[Approval::Permission, Approval::Reason]);
    assert!(Admitted::<op::LiftHold>::check(&alone.call().unwrap()).is_err());
    for statement in [
        "UPDATE consent.hold SET state = 'lifted'",
        "UPDATE consent.hold SET state = 'lifted', lifted_at = now(), lift_reason = 'x', \
         lifted_by = placed_by, lift_second = placed_by",
        "UPDATE consent.hold SET categories = '{logs}'",
        "DELETE FROM consent.hold",
    ] {
        assert!(world.refuses(statement), "{statement}");
    }
    let two = world.staff::<op::LiftHold>(&[Approval::FourEyes, Approval::Reason]);
    let lifted = call!(world, lift_hold, op::LiftHold, two, value.clone()).unwrap();
    assert_eq!(format!("{:?}", lifted.hold.state), "Lifted");
    let again = world.staff::<op::LiftHold>(&[Approval::FourEyes, Approval::Reason]);
    let refused = call!(world, lift_hold, op::LiftHold, again, value);
    assert!(code(&refused).contains("ILLEGAL_STATE_CHANGE"));
    assert!(world.refuses("UPDATE consent.hold SET state = 'active'"));

    let admitted = world.staff::<op::ListHolds>(&[Approval::Permission]);
    let filter = request::<op::ListHolds>(json!({"state": "CONSENT_HOLD_STATE_LIFTED"}));
    let found = world
        .module
        .list_holds(&mut world.context(), &admitted, filter)
        .await
        .unwrap();
    assert_eq!(found.holds.len(), 1);
    assert!(found.holds[0].reason.is_some());
    assert_eq!(
        world
            .db
            .ask("SELECT position('court'::bytea IN reason) FROM consent.hold"),
        "0"
    );
}

#[tokio::test]
async fn an_incomplete_or_short_configuration_deletes_nothing() {
    let world = World::new().await;
    let store = Store::new(&world);
    store.put("messages", "m1", &[PERSON], 90);
    store.put("location", "l1", &[PERSON], 90);
    let mut missing = rules();
    let location = missing
        .iter_mut()
        .find(|r| r.category == "location")
        .unwrap();
    location.period_days = None;
    assert!(publish(&world, missing).await);
    // Verifies: CNS-061.
    // Example: CNS-061/a.
    retain(&world, &store).await;
    retain(&world, &store).await;
    assert_eq!(store.acted(), Vec::<String>::new());
    assert_eq!(
        world
            .db
            .ask("SELECT state || count(*) FROM consent.run GROUP BY state"),
        "failed1"
    );
    let alerts = "SELECT count(*) FROM consent.kit_jobs WHERE key LIKE 'retention_incomplete:%'";
    assert_eq!(world.db.ask(alerts), "1");
    // A category that a new set leaves out has no rule any more.
    assert!(publish(&world, rules()).await);
    let without: Vec<_> = rules()
        .into_iter()
        .filter(|r| r.category != "logs")
        .collect();
    assert!(publish(&world, without).await);
    assert_eq!(world.db.ask("SELECT consent.rules_complete()"), "f");
    // Verifies: CNS-065.
    let mut short = rules();
    let movements = short
        .iter_mut()
        .find(|r| r.category == "movements")
        .unwrap();
    movements.period_days = Some(3649);
    assert!(!publish(&world, short).await);
    assert!(
        world.refuses(
            "UPDATE consent.retention_rule SET period_days = 1 WHERE category = 'movements'"
        )
    );
}

#[tokio::test]
async fn the_job_deletes_what_has_ended_and_no_hold_covers() {
    let world = World::new().await;
    assert!(publish(&world, rules()).await);
    let store = Store::new(&world);
    store.put("messages", "due", &[PERSON], 31);
    store.put("messages", "young", &[PERSON], 29);
    store.put("messages", "held-party", &[crate::world::MINOR], 31);
    store.put("messages", "held-case", &[PERSON, CASE], 31);
    store.put("location", "other-category", &[crate::world::MINOR], 31);
    place(&world, crate::world::MINOR, &["messages"]).await;
    place(&world, CASE, &[]).await;
    // Verifies: CNS-060. Verifies: CNS-063.
    // Example: CNS-063/a.
    retain(&world, &store).await;
    assert_eq!(store.acted(), ["due", "other-category"]);
    // A second call on the same day does nothing more.
    store.put("messages", "late", &[PERSON], 31);
    retain(&world, &store).await;
    assert_eq!(store.acted(), ["due", "other-category"]);
    let admitted = world.staff::<op::GetRetentionReport>(&[Approval::Permission]);
    let report = world
        .module
        .get_retention_report(
            &mut world.context(),
            &admitted,
            request::<op::GetRetentionReport>(json!({})),
        )
        .await
        .unwrap();
    let counts: Vec<_> = report.runs[0]
        .counts
        .iter()
        .map(|c| (c.category.as_str().to_owned(), c.found, c.done, c.held))
        .collect();
    assert_eq!(
        counts,
        [
            ("location".to_owned(), 1, 1, 0),
            ("messages".to_owned(), 3, 1, 2)
        ]
    );
    assert!(world.refuses("UPDATE consent.run_item SET outcome = 'done' WHERE outcome = 'held'"));
}

#[tokio::test]
async fn a_stopped_run_goes_on_and_acts_once() {
    let world = World::new().await;
    assert!(publish(&world, rules()).await);
    let store = Store::new(&world);
    store.put("messages", "a", &[PERSON], 31);
    store.put("messages", "b", &[crate::world::MINOR], 31);
    // The program stops after the items are recorded and before the result is.
    let stop = "CREATE FUNCTION consent.stop() RETURNS trigger LANGUAGE plpgsql SECURITY DEFINER
         AS $$ BEGIN IF NEW.outcome = 'done' THEN
         PERFORM pg_terminate_backend(pg_backend_pid()); END IF; RETURN NEW; END $$";
    let _ = world.db.ask(stop);
    let _ = world.db.ask(
        "CREATE TRIGGER zz_stop BEFORE UPDATE ON consent.run_item
         FOR EACH ROW EXECUTE FUNCTION consent.stop()",
    );
    let mut context = world.context();
    assert!(world.module.retain(&mut context, &store).await.is_err());
    let _ = world.db.ask("DROP TRIGGER zz_stop ON consent.run_item");
    // Somebody else still holds the run.
    retain(&world, &store).await;
    assert_eq!(world.db.ask("SELECT state FROM consent.run"), "running");
    // A hold that came in the meantime keeps what has not been done.
    store.put("messages", "b", &[crate::world::MINOR], 31);
    place(&world, crate::world::MINOR, &[]).await;
    world.by_the_owner("run", "UPDATE consent.run SET lease_until = now()");
    store.acted.lock().unwrap().clear();
    // Verifies: CNS-062.
    retain(&world, &store).await;
    assert!(store.acted().is_empty() || store.acted() == ["a"]);
    assert_eq!(
        world.db.ask(
            "SELECT string_agg(item_id || outcome, ',' ORDER BY item_id) FROM consent.run_item"
        ),
        "adone,bheld"
    );
    assert_eq!(world.db.ask("SELECT state FROM consent.run"), "finished");
}

#[tokio::test(flavor = "multi_thread")]
async fn two_runners_act_on_an_item_once_and_a_silent_module_fails_the_run() {
    let world = World::new().await;
    assert!(publish(&world, rules()).await);
    let store = Store::new(&world);
    for id in ["a", "b", "c"] {
        store.put("messages", id, &[PERSON], 31);
    }
    tokio::join!(retain(&world, &store), retain(&world, &store));
    assert_eq!(store.acted(), ["a", "b", "c"]);
    world.by_the_owner("run", "UPDATE consent.run SET day = day - 1");
    store.silent.store(true, Ordering::SeqCst);
    retain(&world, &store).await;
    assert_eq!(
        world
            .db
            .ask("SELECT count(*) FROM consent.run WHERE state = 'failed'"),
        "1"
    );
}

/// Places a hold while the first item of a page is being acted on.
struct Interrupted<'h> {
    world: &'h World,
    store: &'h Store,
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
        self.store.delete_party(module, party, keep)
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
            if item == "a" {
                place(self.world, PERSON, &[]).await;
            }
            done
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
        world: &world,
        store: &store,
    };
    let mut context = world.context();
    // Verifies: CNS-063.
    world.module.retain(&mut context, &holders).await.unwrap();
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
