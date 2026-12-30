// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Slots, queue and counts of each connector in this instance (`CNX-026`, `CNX-032`). Each
//! instance uses an equal share of what holds for the whole cell.

use core::time::Duration;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use crate::ConnectorError;
use crate::fault::Fault;
use crate::module::ConnectorModule;

/// The slots and queue of one connector.
#[derive(Clone)]
struct Lane {
    share: usize,
    slots: Arc<Semaphore>,
    queue: Arc<Semaphore>,
}

#[derive(Default)]
pub(crate) struct Slots {
    lanes: Mutex<BTreeMap<String, Lane>>,
    /// Minute and number of requests of an operation in it.
    counts: Mutex<BTreeMap<(String, String), (i64, u32)>>,
}

fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ConnectorModule {
    fn lane(&self, connector: &str) -> Lane {
        let settings = self.ports().settings();
        let share = |all: u32| {
            let part = all.checked_div(settings.instances).unwrap_or(all).max(1);
            usize::try_from(part).unwrap_or(1)
        };
        let new = || Lane {
            share: share(settings.slots),
            slots: Arc::new(Semaphore::new(share(settings.slots))),
            queue: Arc::new(Semaphore::new(share(settings.queue))),
        };
        held(&self.0.load.lanes)
            .entry(connector.to_owned())
            .or_insert_with(new)
            .clone()
    }

    /// Slots in use and in all of this instance for a connector.
    pub(crate) fn slots_of(&self, connector: &str) -> (u32, u32) {
        let lane = self.lane(connector);
        let used = lane.share.saturating_sub(lane.slots.available_permits());
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        (count(used), count(lane.share))
    }

    /// A free slot, or none. After a breaker has closed, `recovered` is when: the slots start
    /// at a tenth and double every 10 s (`CNX-034`).
    pub(crate) fn slot(
        &self,
        connector: &str,
        recovered: Option<i64>,
    ) -> Option<OwnedSemaphorePermit> {
        let lane = self.lane(connector);
        self.room(&lane, recovered)
            .then(|| lane.slots.try_acquire_owned().ok())
            .flatten()
    }

    fn room(&self, lane: &Lane, recovered: Option<i64>) -> bool {
        let Some(since) = recovered else {
            return true;
        };
        let age = self
            .0
            .clock
            .now()
            .unix_millis()
            .saturating_sub(since)
            .max(0);
        let steps = u32::try_from(age / 10_000).unwrap_or(u32::MAX).min(8);
        let factor = 1_usize.checked_shl(steps).unwrap_or(1);
        let open = lane.share.saturating_mul(factor) / 10;
        lane.share.saturating_sub(lane.slots.available_permits()) < open.clamp(1, lane.share)
    }

    /// A slot, after waiting in the queue; `WLT-1602` at once if slots and queue are full.
    pub(crate) async fn queued(
        &self,
        connector: &str,
        recovered: Option<i64>,
        longest: Duration,
    ) -> Result<OwnedSemaphorePermit, Fault> {
        let lane = self.lane(connector);
        let busy = || Fault::Own(ConnectorError::ConnectorBusy);
        if !self.room(&lane, recovered) {
            return Err(busy());
        }
        if let Ok(slot) = Arc::clone(&lane.slots).try_acquire_owned() {
            return Ok(slot);
        }
        let _place = lane.queue.try_acquire().map_err(|_| busy())?;
        let waited = tokio::time::timeout(longest, lane.slots.acquire_owned()).await;
        waited.ok().and_then(Result::ok).ok_or_else(busy)
    }

    /// Counts one request without money; false above the share of the registered number.
    pub(crate) fn count(&self, connector: &str, operation: &str, per_minute: u32) -> bool {
        let instances = self.ports().settings().instances;
        let share = per_minute
            .checked_div(instances)
            .unwrap_or(per_minute)
            .max(1);
        let minute = self.0.clock.now().unix_millis() / 60_000;
        let mut counts = held(&self.0.load.counts);
        let key = (connector.to_owned(), operation.to_owned());
        let entry = counts.entry(key).or_insert((minute, 0));
        if entry.0 != minute {
            *entry = (minute, 0);
        }
        if entry.1 >= share {
            return false;
        }
        entry.1 = entry.1.saturating_add(1);
        true
    }
}
