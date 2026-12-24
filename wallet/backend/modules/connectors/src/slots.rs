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
            slots: Arc::new(Semaphore::new(share(settings.slots))),
            queue: Arc::new(Semaphore::new(share(settings.queue))),
        };
        held(&self.0.load.lanes)
            .entry(connector.to_owned())
            .or_insert_with(new)
            .clone()
    }

    /// A free slot, or none.
    pub(crate) fn slot(&self, connector: &str) -> Option<OwnedSemaphorePermit> {
        self.lane(connector).slots.try_acquire_owned().ok()
    }

    /// A slot, after waiting in the queue; `WLT-1602` at once if slots and queue are full.
    pub(crate) async fn queued(
        &self,
        connector: &str,
        longest: Duration,
    ) -> Result<OwnedSemaphorePermit, Fault> {
        let lane = self.lane(connector);
        if let Ok(slot) = Arc::clone(&lane.slots).try_acquire_owned() {
            return Ok(slot);
        }
        let busy = || Fault::Own(ConnectorError::ConnectorBusy);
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
