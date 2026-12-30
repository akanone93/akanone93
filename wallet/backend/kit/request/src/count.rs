// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Counting over a sliding window, in memory with a bounded number of keys.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use kit_ids::Instant;

/// A window is cut into ten slices. Eleven are added up, so that no stretch of the length of
/// the window ever holds more than the limit.
const SLICES: i64 = 10;
const KEPT: usize = 11;

/// So many in so long.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    /// The most.
    pub limit: u32,
    /// The length of the window.
    pub span: Duration,
}

/// The count that all instances of a part share.
pub trait SharedCount: Send + Sync {
    /// Adds to the count of a key and gives the total in the window, this included; nothing if
    /// the shared count cannot be reached.
    fn add(&self, key: &str, span: Duration, amount: u32, now: Instant) -> Option<u64>;
}

#[derive(Clone, Copy, Default)]
struct Slices([(i64, u32); KEPT]);

impl Slices {
    fn live(&self, current: i64) -> impl Iterator<Item = &(i64, u32)> {
        let oldest = current.saturating_sub(SLICES);
        self.0
            .iter()
            .filter(move |(at, count)| *count > 0 && *at >= oldest)
    }

    /// Adds if the limit allows it; otherwise how long until the oldest slice leaves.
    fn add(&mut self, window: Window, amount: u32, millis: i64) -> Result<(), Duration> {
        let slice = i64::try_from(window.span.as_millis())
            .unwrap_or(i64::MAX)
            .checked_div(SLICES)
            .unwrap_or(1)
            .max(1);
        let current = millis.checked_div_euclid(slice).unwrap_or(0);
        let held: u64 = self.live(current).map(|(_, n)| u64::from(*n)).sum();
        if held.saturating_add(u64::from(amount)) > u64::from(window.limit) {
            let oldest = self.live(current).map(|(at, _)| *at).min();
            let leaves = oldest.unwrap_or(current).saturating_add(SLICES + 1);
            let wait = leaves.saturating_mul(slice).saturating_sub(millis);
            return Err(Duration::from_millis(u64::try_from(wait).unwrap_or(1)));
        }
        let place = usize::try_from(current.rem_euclid(SLICES + 1)).unwrap_or(0);
        if let Some(entry) = self.0.get_mut(place) {
            let before = if entry.0 == current { entry.1 } else { 0 };
            *entry = (current, before.saturating_add(amount));
        }
        Ok(())
    }

    fn idle(&self, window: Window, millis: i64) -> bool {
        let mut probe = *self;
        // Nothing is held exactly when the whole limit still fits.
        probe.add(window, window.limit, millis).is_ok()
    }
}

#[derive(Default)]
struct State<K> {
    /// Each key with the window it was counted against.
    keys: BTreeMap<K, (Window, Slices)>,
    /// Shared by the keys for which there is no room.
    overflow: Slices,
}

/// Counts by key against one window. The number of keys is bounded: when it is full, the keys
/// without a count are dropped, and what still does not fit is counted together.
pub struct Counter<K> {
    most: usize,
    state: Mutex<State<K>>,
}

impl<K: Ord + Clone> Counter<K> {
    /// A counter with room for so many keys.
    #[must_use]
    pub const fn new(most: usize) -> Self {
        Self {
            most,
            state: Mutex::new(State {
                keys: BTreeMap::new(),
                overflow: Slices([(0, 0); KEPT]),
            }),
        }
    }

    /// Counts `amount` for the key.
    ///
    /// # Errors
    /// How long to wait, if the window is full; nothing is counted then.
    pub fn take(&self, key: &K, window: Window, amount: u32, now: Instant) -> Result<(), Duration> {
        let millis = now.unix_millis();
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((own, slices)) = state.keys.get_mut(key) {
            *own = window;
            return slices.add(window, amount, millis);
        }
        if state.keys.len() >= self.most {
            // Each key by its own window: a short one must not forget a long one.
            state
                .keys
                .retain(|_, (own, slices)| !slices.idle(*own, millis));
        }
        if state.keys.len() >= self.most {
            return state.overflow.add(window, amount, millis);
        }
        let mut slices = Slices::default();
        let taken = slices.add(window, amount, millis);
        state.keys.insert(key.clone(), (window, slices));
        taken
    }
}
