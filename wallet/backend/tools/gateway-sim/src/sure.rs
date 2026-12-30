// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A simulator stops on a fault: there is nobody to answer. One place for that, and the few
//! things that a test controls.

use core::fmt::Debug;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use aws_lc_rs::rand::SystemRandom;
use kit_ids::{Clock, Instant, Random};

pub(crate) trait Sure<T> {
    fn sure(self) -> T;
}

impl<T, E: Debug> Sure<T> for Result<T, E> {
    #[expect(clippy::panic, reason = "a simulator for tests stops on a fault")]
    fn sure(self) -> T {
        match self {
            Ok(value) => value,
            Err(fault) => panic!("the simulator failed: {fault:?}"),
        }
    }
}

impl<T> Sure<T> for Option<T> {
    fn sure(self) -> T {
        self.ok_or("nothing").sure()
    }
}

pub(crate) fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[expect(
    clippy::disallowed_methods,
    reason = "keys and signatures of the simulator need no seed"
)]
pub(crate) fn system() -> SystemRandom {
    SystemRandom::new()
}

/// A clock that stands still.
pub(crate) struct Still(pub(crate) Instant);

impl Clock for Still {
    fn now(&self) -> Instant {
        self.0
    }
}

/// Bytes that count up, the same in every run.
#[derive(Default)]
pub(crate) struct Counted(AtomicU64);

impl Random for Counted {
    fn fill(&self, buffer: &mut [u8]) {
        for part in buffer.chunks_mut(8) {
            let next = self.0.fetch_add(0x9e37_79b9_7f4a_7c15, Ordering::Relaxed);
            for (to, from) in part.iter_mut().zip(next.to_be_bytes()) {
                *to = from;
            }
        }
    }
}
