// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Places of a program: a fifth is kept for what is urgent (`SCR-141`), work is shed in the
//! order of `QLT-024`, no caller takes all places, the expensive kinds have pools of their own
//! (`SCR-142`), and each external system has its own limits (`QLT-023`).

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use kit_errors::GeneralError;
use tokio::sync::Semaphore;
use tokio::time::timeout;

/// When a shed request may come again.
const RETRY: Duration = Duration::from_secs(5);

/// The kind of work, the first to be shed first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    /// Exports and reports.
    Report,
    /// Insights.
    Insight,
    /// Search.
    Search,
    /// History.
    History,
    /// The marketplace.
    Marketplace,
    /// New quotes.
    Quote,
    /// Everything else.
    Ordinary,
    /// Sign-in, shed last.
    SignIn,
    /// The emergency stop, shed last.
    EmergencyStop,
    /// A confirmed movement, shed last.
    ConfirmedMovement,
}

impl Work {
    /// The share of the places, in percent, above which this work is refused. All but the
    /// urgent kinds together stay below 80, which keeps 20 for those.
    const fn ceiling(self) -> u64 {
        match self {
            Self::Report => 40,
            Self::Insight => 45,
            Self::Search => 50,
            Self::History => 55,
            Self::Marketplace => 60,
            Self::Quote => 65,
            Self::Ordinary => 80,
            Self::SignIn | Self::EmergencyStop | Self::ConfirmedMovement => 100,
        }
    }
}

#[derive(Default)]
struct Held {
    used: u32,
    callers: BTreeMap<String, u32>,
}

/// So many places, such as workers or connections of a database.
#[derive(Clone)]
pub struct Pool {
    places: u32,
    per_caller: u32,
    held: Arc<Mutex<Held>>,
}

/// One place, which is free again when it is dropped.
pub struct Slot {
    caller: String,
    held: Arc<Mutex<Held>>,
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.used = held.used.saturating_sub(1);
        if let Some(count) = held.callers.get_mut(&self.caller) {
            *count = count.saturating_sub(1);
            if *count == 0 {
                held.callers.remove(&self.caller);
            }
        }
    }
}

impl Pool {
    /// A pool of `places`, of which one caller holds at most `per_caller`; nothing for fewer
    /// than 5 places, or a caller who could take all of them.
    #[must_use]
    pub fn new(places: u32, per_caller: u32) -> Option<Self> {
        let fits = places >= 5 && per_caller >= 1 && per_caller < places;
        fits.then(|| Self {
            places,
            per_caller,
            held: Arc::default(),
        })
    }

    /// Takes a place.
    ///
    /// # Errors
    /// `WLT-0009` with a retry time if this kind of work is shed, the pool is full, or the
    /// caller holds its most.
    pub fn enter(&self, caller: &str, work: Work) -> Result<Slot, GeneralError> {
        let refused = GeneralError::TooManyRequests { after: RETRY };
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let ceiling = u64::from(self.places)
            .saturating_mul(work.ceiling())
            .checked_div(100)
            .unwrap_or(0);
        let own = held.callers.get(caller).copied().unwrap_or(0);
        if u64::from(held.used) >= ceiling || own >= self.per_caller {
            return Err(refused);
        }
        held.used = held.used.saturating_add(1);
        held.callers
            .insert(caller.to_owned(), own.saturating_add(1));
        Ok(Slot {
            caller: caller.to_owned(),
            held: Arc::clone(&self.held),
        })
    }
}

/// Why a call to an external system gave no answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutsideFault {
    /// Not sent: no such system.
    NotListed,
    /// Not sent: too many wait already, or the time passed while waiting.
    Full,
    /// Sent, and no answer came in time. Nobody knows what happened.
    Unknown,
}

struct System {
    waiting: Semaphore,
    connections: Semaphore,
    time: Duration,
}

/// The limits of each external system, so that a slow one delays only what needs it.
#[derive(Default)]
pub struct Outside(BTreeMap<&'static str, System>);

impl Outside {
    /// Adds a system with its most connections, waiting requests and time.
    #[must_use]
    pub fn with(
        mut self,
        name: &'static str,
        connections: u16,
        waiting: u16,
        time: Duration,
    ) -> Self {
        let held = usize::from(connections).saturating_add(usize::from(waiting));
        let system = System {
            waiting: Semaphore::new(held),
            connections: Semaphore::new(usize::from(connections)),
            time,
        };
        self.0.insert(name, system);
        self
    }

    /// Runs one call to a system within its limits.
    ///
    /// # Errors
    /// Whether the call was not sent, or was sent and its result is unknown.
    pub async fn call<T>(
        &self,
        name: &str,
        work: impl Future<Output = T>,
    ) -> Result<T, OutsideFault> {
        let system = self.0.get(name).ok_or(OutsideFault::NotListed)?;
        let _place = system
            .waiting
            .try_acquire()
            .map_err(|_| OutsideFault::Full)?;
        let turn = timeout(system.time, system.connections.acquire()).await;
        let Ok(Ok(_connection)) = turn else {
            return Err(OutsideFault::Full);
        };
        timeout(system.time, work)
            .await
            .map_err(|_| OutsideFault::Unknown)
    }
}
