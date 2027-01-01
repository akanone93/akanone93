// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What counts once, in the memory of the only instance. The channel keys that open a call are
//! given to one instance as well; a second one needs a store that both share (`PLT-070`).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use api::{Shared, Used};
use kit_contract::Assurance;
use kit_ids::Clock;
use proofs::Hash;

/// The most IDs and the most levels that are remembered. Beyond them the store cannot tell,
/// and nothing is accepted on its word.
const MOST: usize = 2_000_000;
/// How long a level of a phone is asked for, in milliseconds (`PLT-074`).
const LEVEL: i64 = 24 * 60 * 60 * 1_000;

#[derive(Default)]
struct State {
    used: BTreeMap<(Used, Vec<u8>), i64>,
    levels: BTreeMap<[u8; 32], (Assurance, i64)>,
    /// When what has ended was last forgotten.
    swept: i64,
}

/// The store.
pub(crate) struct Once {
    clock: Arc<dyn Clock>,
    /// What ends before this instant may have been used before the start.
    from: i64,
    most: usize,
    state: Mutex<State>,
}

impl Once {
    /// An empty store. `longest` is the longest time in milliseconds that an ID has to be
    /// remembered: one that could have been used before the start is not known.
    pub(crate) fn new(clock: Arc<dyn Clock>, longest: i64) -> Self {
        let from = clock.now().unix_millis().saturating_add(longest);
        Self {
            clock,
            from,
            most: MOST,
            state: Mutex::default(),
        }
    }

    fn use_one(&self, kind: Used, id: &[u8], until: i64) -> Option<bool> {
        let now = self.clock.now().unix_millis();
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if now.saturating_sub(state.swept) > 10_000 || state.used.len() >= self.most {
            state.used.retain(|_, until| *until >= now);
            state
                .levels
                .retain(|_, (_, at)| now.saturating_sub(*at) < LEVEL);
            state.swept = now;
        }
        let key = (kind, id.to_vec());
        if state.used.contains_key(&key) {
            return Some(false);
        }
        if until < self.from || state.used.len() >= self.most {
            return None;
        }
        state.used.insert(key, until);
        Some(true)
    }
}

impl Shared for Once {
    fn first_use(
        &self,
        kind: Used,
        id: &[u8],
        until: i64,
    ) -> impl Future<Output = Option<bool>> + Send {
        std::future::ready(self.use_one(kind, id, until))
    }

    fn keep_level(&self, key: &Hash, level: Assurance, at: i64) -> impl Future<Output = ()> + Send {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let known = state.levels.contains_key(key.as_bytes());
        // A phone whose level does not fit is not known on the second address, which refuses it.
        if known || state.levels.len() < self.most {
            state.levels.insert(*key.as_bytes(), (level, at));
        }
        std::future::ready(())
    }

    fn last_level(&self, key: &Hash) -> impl Future<Output = Option<(Assurance, i64)>> + Send {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        std::future::ready(state.levels.get(key.as_bytes()).copied())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use kit_ids::{FixedClock, Instant};

    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    fn store() -> (Once, Arc<FixedClock>) {
        let clock = Arc::new(FixedClock::new(Instant::from_unix_millis(NOW).unwrap()));
        (Once::new(clock.clone(), 90_000), clock)
    }

    // Verifies: PLT-070.
    #[test]
    fn an_id_counts_once_and_one_from_before_the_start_is_not_known() {
        let (once, clock) = store();
        let later = NOW + 90_000;
        assert_eq!(once.use_one(Used::Pass, b"a", later), Some(true));
        assert_eq!(once.use_one(Used::Pass, b"a", later), Some(false));
        assert_eq!(once.use_one(Used::Assertion, b"a", later), Some(true));
        assert_eq!(once.use_one(Used::Pass, b"b", later - 1), None);
        // It is remembered until its time has passed, and not one moment less.
        for (now, answer) in [(later, Some(false)), (later + 20_000, Some(true))] {
            clock.set(Instant::from_unix_millis(now).unwrap());
            assert_eq!(once.use_one(Used::Pass, b"a", later + 30_000), answer);
        }
    }

    #[test]
    fn a_full_store_says_that_it_cannot_tell() {
        let (mut once, _) = store();
        once.most = 2;
        for (id, answer) in [(b"a", Some(true)), (b"b", Some(true)), (b"c", None)] {
            assert_eq!(once.use_one(Used::Pass, id, NOW + 90_000), answer);
        }
        assert_eq!(once.use_one(Used::Pass, b"a", NOW + 90_000), Some(false));
    }

    #[test]
    fn of_many_at_the_same_time_one_is_the_first() {
        let (once, _) = store();
        let firsts: usize = std::thread::scope(|scope| {
            let work = || usize::from(once.use_one(Used::Pass, b"a", NOW + 90_000) == Some(true));
            // Threads of the test only: no call is in hand that they could carry along.
            let begin = || std::thread::Builder::new().spawn_scoped(scope, work);
            let all: Vec<_> = (0..8).map(|_| begin().unwrap()).collect();
            all.into_iter().map(|one| one.join().unwrap()).sum()
        });
        assert_eq!(firsts, 1);
    }
}
