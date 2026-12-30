// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The step boundaries of cut-off, decision and payout. With the feature `crash` a test ends
//! the work at one of them; a normal build has nothing here.

use crate::fault::Fault;

/// How many boundaries are still passed before the work ends.
#[derive(Clone, Default)]
pub(crate) struct Stops {
    #[cfg(feature = "crash")]
    left: std::sync::Arc<std::sync::atomic::AtomicU32>,
}

impl Stops {
    /// A step boundary.
    #[cfg_attr(
        not(feature = "crash"),
        expect(clippy::unused_self, clippy::unnecessary_wraps, reason = "test hook")
    )]
    pub(crate) fn point(&self) -> Result<(), Fault> {
        #[cfg(feature = "crash")]
        {
            use std::sync::atomic::Ordering::SeqCst;
            let before = self
                .left
                .try_update(SeqCst, SeqCst, |left| left.checked_sub(1));
            if before == Ok(1) {
                return Err(Fault::Stopped);
            }
        }
        Ok(())
    }
}

#[cfg(feature = "crash")]
impl<O> crate::SettlementModule<O> {
    /// Lets the work end at the `nth` of the following step boundaries, 0 for never, and
    /// returns how many were still to pass before.
    #[must_use]
    pub fn stop_at(&self, nth: u32) -> u32 {
        self.stops
            .left
            .swap(nth, std::sync::atomic::Ordering::SeqCst)
    }
}
