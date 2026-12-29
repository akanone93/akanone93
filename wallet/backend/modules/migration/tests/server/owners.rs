// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The owner modules of the tests: one effect for each key, and every write counted.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use tokio::sync::Notify;

use kit_contract::shared::queue::QueueItem;
use kit_ids::{MigrationRunId, PartyId};
use kit_money::Money;
use migration::{Candidate, Desk, Object, Opening, Owners, Person, PortError, Work};

pub(crate) type Gate = Arc<(Notify, Notify)>;

#[derive(Default)]
pub(crate) struct State {
    /// ID by key of the effect.
    pub(crate) made: BTreeMap<String, String>,
    pub(crate) objects: Vec<(String, BTreeMap<&'static str, String>, bool)>,
    /// Wallet, balance and held by key.
    pub(crate) journals: BTreeMap<String, (String, Money, Money)>,
    pub(crate) levels: Vec<(String, u8)>,
    pub(crate) candidates: BTreeMap<String, Vec<Candidate>>,
    /// Postings that happen although their answer is lost.
    pub(crate) lost: usize,
    pub(crate) safeguarded: Vec<Money>,
    pub(crate) uncleared: Vec<Money>,
    pub(crate) writes: usize,
    pub(crate) moved: bool,
    pub(crate) reversed: BTreeMap<String, (String, Money)>,
    pub(crate) removed: Vec<String>,
    /// A posting waits here: it says that it has arrived and waits to be let go.
    pub(crate) gate: Option<Gate>,
    pub(crate) updates: Vec<BTreeMap<&'static str, String>>,
    /// Object types, or `level`, that the owner refuses.
    pub(crate) refuses: Vec<&'static str>,
}

#[derive(Default)]
pub(crate) struct Fake {
    pub(crate) state: Mutex<State>,
}

impl Fake {
    /// The owner knows this candidate for the telephone number.
    pub(crate) fn holds(&self, telephone: &str, candidate: Candidate) {
        let mut state = self.state.lock().unwrap();
        state.candidates.insert(telephone.into(), vec![candidate]);
    }
}

fn now<'a, T: Send + 'a>(value: Result<T, PortError>) -> Work<'a, T> {
    Box::pin(async move { value })
}

impl Owners for Fake {
    fn candidates<'a>(&'a self, persons: &'a [Person]) -> Work<'a, Vec<Vec<Candidate>>> {
        let state = self.state.lock().unwrap();
        let found = persons.iter().map(|p| {
            state
                .candidates
                .get(&p.telephone)
                .cloned()
                .unwrap_or_default()
        });
        now(Ok(found.collect()))
    }

    fn create<'a>(&'a self, object: &'a Object) -> Work<'a, String> {
        let mut state = self.state.lock().unwrap();
        if state.refuses.contains(&object.object_type) {
            return now(Err(PortError::Refused("above_allowed")));
        }
        state.writes += 1;
        if let Some(first) = state.made.get(&object.key) {
            return now(Ok(first.clone()));
        }
        let id = format!("pty_01m8qedc00e00800000000{:04}", state.made.len() + 100);
        state.made.insert(object.key.clone(), id.clone());
        let kept = (
            object.object_type.to_string(),
            object.fields.clone(),
            object.active,
        );
        state.objects.push(kept);
        now(Ok(id))
    }

    fn update<'a>(&'a self, _: &'a str, object: &'a Object) -> Work<'a, ()> {
        let mut state = self.state.lock().unwrap();
        state.writes += 1;
        state.updates.push(object.fields.clone());
        now(Ok(()))
    }

    fn destination_passes<'a>(&'a self, _: &'a str, destination: &'a str) -> Work<'a, bool> {
        now(Ok(destination != "closed"))
    }

    fn set_level<'a>(&'a self, party: &'a str, level: u8, _: &'a str) -> Work<'a, ()> {
        let mut state = self.state.lock().unwrap();
        if state.refuses.contains(&"level") {
            return now(Err(PortError::Refused("above_allowed")));
        }
        state.writes += 1;
        state.levels.push((party.to_string(), level));
        now(Ok(()))
    }

    fn post_openings<'a>(
        &'a self,
        batch: &'a [Opening],
    ) -> Work<'a, Vec<Result<(), &'static str>>> {
        let mut state = self.state.lock().unwrap();
        state.writes += 1;
        for one in batch {
            let journal = (one.wallet.clone(), one.balance, one.held);
            state.journals.entry(one.key.clone()).or_insert(journal);
        }
        if state.lost > 0 {
            state.lost -= 1;
            return now(Err(PortError::Unknown));
        }
        let gate = state.gate.take();
        drop(state);
        Box::pin(async move {
            if let Some(gate) = gate {
                gate.0.notify_one();
                gate.1.notified().await;
            }
            Ok(batch.iter().map(|_| Ok(())).collect())
        })
    }

    fn moved<'a>(&'a self, _: &'a [String]) -> Work<'a, bool> {
        now(Ok(self.state.lock().unwrap().moved))
    }

    fn close_for_rollback<'a>(&'a self, _: &'a [String]) -> Work<'a, ()> {
        let moved = self.state.lock().unwrap().moved;
        now((!moved).then_some(()).ok_or(PortError::Refused("moved")))
    }

    fn reverse_openings<'a>(
        &'a self,
        batch: &'a [Opening],
    ) -> Work<'a, Vec<Result<(), &'static str>>> {
        let mut state = self.state.lock().unwrap();
        for one in batch {
            let journal = (one.wallet.clone(), one.balance);
            state.reversed.entry(one.key.clone()).or_insert(journal);
        }
        now(Ok(batch.iter().map(|_| Ok(())).collect()))
    }

    fn remove<'a>(&'a self, _: &'a str, target: &'a str, _: &'a str) -> Work<'a, ()> {
        let mut state = self.state.lock().unwrap();
        if !state.removed.iter().any(|r| r == target) {
            state.removed.push(target.into());
        }
        now(Ok(()))
    }

    fn safeguarded(&self, _: MigrationRunId) -> Work<'_, Vec<Money>> {
        now(Ok(self.state.lock().unwrap().safeguarded.clone()))
    }

    fn uncleared(&self, _: MigrationRunId) -> Work<'_, Vec<Money>> {
        now(Ok(self.state.lock().unwrap().uncleared.clone()))
    }
}

pub(crate) fn candidate(party: &str, identity: bool, telephone: bool, rest: bool) -> Candidate {
    Candidate {
        party: PartyId::parse(party).unwrap(),
        identity_number: identity,
        active: true,
        telephone,
        name: rest,
        birth_date: rest,
    }
}

/// The queue of staff: what stands in it now.
#[derive(Default)]
pub(crate) struct Desks {
    pub(crate) items: Mutex<BTreeMap<String, String>>,
    pub(crate) down: std::sync::atomic::AtomicBool,
}

impl Desks {
    pub(crate) fn reasons(&self) -> Vec<String> {
        let mut all: Vec<String> = self.items.lock().unwrap().values().cloned().collect();
        all.sort();
        all
    }

    fn answer(&self) -> Result<(), PortError> {
        let down = self.down.load(std::sync::atomic::Ordering::SeqCst);
        (!down).then_some(()).ok_or(PortError::Unknown)
    }
}

impl Desk for Desks {
    fn put<'a>(&'a self, item: &'a QueueItem) -> Work<'a, ()> {
        let done = self.answer().map(|()| {
            let mut items = self.items.lock().unwrap();
            items.insert(item.id.to_string(), item.reason_code.to_string());
        });
        now(done)
    }

    fn withdraw<'a>(&'a self, id: &'a str) -> Work<'a, ()> {
        let done = self.answer().map(|()| {
            self.items.lock().unwrap().remove(id);
        });
        now(done)
    }
}
