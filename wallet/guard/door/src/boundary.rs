// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The step boundaries of a call (`VER-050`), as in the kit of the working side: a test is told
//! of each one and may stop the program there. Without the feature `crash`, which only tests
//! use, a registration does nothing.

#[cfg(feature = "crash")]
use std::sync::Arc;

/// Where at a call the program can stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    /// Before the connection is made.
    BeforeConnecting,
    /// Connected, before the request leaves.
    BeforeSending,
    /// The answer arrived, before the caller has it.
    BeforeStoring,
}

/// What a test is told of each boundary that is reached.
#[cfg(feature = "crash")]
pub trait Watch: Send + Sync {
    /// The program is at this boundary.
    fn reached(&self, moment: Moment);
}

/// The boundaries of a program.
#[derive(Clone, Default)]
pub struct Boundaries {
    #[cfg(feature = "crash")]
    watch: Option<Arc<dyn Watch>>,
}

impl Boundaries {
    /// Boundaries that tell a test of each one that is reached.
    #[cfg(feature = "crash")]
    #[must_use]
    pub fn watched(watch: Arc<dyn Watch>) -> Self {
        Self { watch: Some(watch) }
    }

    /// Registers that the call is at this boundary.
    pub fn step_boundary(&self, moment: Moment) {
        #[cfg(feature = "crash")]
        if let Some(watch) = &self.watch {
            watch.reached(moment);
        }
        #[cfg(not(feature = "crash"))]
        let _ = moment;
    }
}
