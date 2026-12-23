// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Clock and source of random values: the only place that asks the operating system.

use crate::Instant;

/// Gives the present time. Every crate receives one from outside.
pub trait Clock: Send + Sync {
    /// The present instant.
    fn now(&self) -> Instant;
}

/// Gives random bytes. Every crate receives one from outside.
pub trait Random: Send + Sync {
    /// Overwrites the whole buffer with random bytes.
    fn fill(&self, buffer: &mut [u8]);
}

/// The clock of the machine, to be made only where a program starts.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    #[expect(
        clippy::disallowed_methods,
        reason = "the one wrapper of the system clock"
    )]
    fn now(&self) -> Instant {
        Instant::from_timestamp(jiff::Timestamp::now())
    }
}

/// The secure random source of the operating system, to be made only where a program starts.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemRandom;

impl Random for SystemRandom {
    #[expect(
        clippy::disallowed_methods,
        reason = "the one wrapper of the random source"
    )]
    fn fill(&self, buffer: &mut [u8]) {
        // A version 4 UUID is drawn from the operating system; bytes 6 and 8 hold the fixed
        // bits of version and variant and are left out.
        for chunk in buffer.chunks_mut(14) {
            let drawn = uuid::Uuid::new_v4().into_bytes();
            let free = drawn
                .iter()
                .enumerate()
                .filter(|(place, _)| *place != 6 && *place != 8);
            for (target, (_, byte)) in chunk.iter_mut().zip(free) {
                *target = *byte;
            }
        }
    }
}

/// A clock that stands still until a test moves it.
#[cfg(feature = "testing")]
#[derive(Debug)]
pub struct FixedClock(std::sync::atomic::AtomicI64);

#[cfg(feature = "testing")]
impl FixedClock {
    /// A clock that shows `start`.
    #[must_use]
    pub fn new(start: Instant) -> Self {
        Self(start.unix_millis().into())
    }

    /// Sets the clock to `to`, forward or back.
    pub fn set(&self, to: Instant) {
        self.0
            .store(to.unix_millis(), std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(feature = "testing")]
impl Clock for FixedClock {
    fn now(&self) -> Instant {
        let millis = self.0.load(std::sync::atomic::Ordering::SeqCst);
        // Only values of real instants are ever stored.
        Instant::from_unix_millis(millis)
            .unwrap_or_else(|_| Instant::from_timestamp(jiff::Timestamp::UNIX_EPOCH))
    }
}

/// A repeatable sequence of bytes for tests. It is predictable and therefore not secure.
#[cfg(feature = "testing")]
#[derive(Debug)]
pub struct SeededRandom(std::sync::atomic::AtomicU64);

#[cfg(feature = "testing")]
impl SeededRandom {
    /// A source whose sequence follows from `seed` alone.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self(seed.into())
    }
}

#[cfg(feature = "testing")]
impl Random for SeededRandom {
    fn fill(&self, buffer: &mut [u8]) {
        for byte in buffer {
            let step = 0x9E37_79B9_7F4A_7C15_u64;
            let state = self
                .0
                .fetch_add(step, std::sync::atomic::Ordering::SeqCst)
                .wrapping_add(step);
            let mixed = (state ^ (state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            let [first, ..] = (mixed ^ (mixed >> 31)).to_le_bytes();
            *byte = first;
        }
    }
}
