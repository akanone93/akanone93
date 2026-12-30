// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The register of step boundaries (`VER-050`): every step that writes or sends calls
//! [`Boundaries::step_boundary`] before it, and after it where the outcome is not yet known to
//! the caller. The list of what must be tested is read from these calls in the sources and from
//! the runs; nobody keeps it by hand.
//!
//! Without the feature `crash`, which only tests use, a call does nothing.

#[cfg(feature = "crash")]
use std::{
    panic::{Location, resume_unwind},
    sync::Arc,
    sync::atomic::{AtomicU32, Ordering},
};

/// Where at a step the program can stop (testing.md §6.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    /// Before the database transaction is committed.
    BeforeChange,
    /// After the commit, before the answer to the caller.
    AfterChange,
    /// After the instruction was signed, before the guard has answered.
    BeforePermit,
    /// After the guard has stored the permit, before the engine has.
    AfterPermit,
    /// After the request to an external system is recorded, before it leaves.
    BeforeSending,
    /// After it left, before an answer arrives.
    AfterSending,
    /// After the answer arrived, before it is stored.
    BeforeStoring,
    /// After a service was given or bought, before the engine was told.
    BeforeReport,
    /// After the final state, before the event is delivered.
    BeforeEvent,
    /// After the event is delivered, before this is recorded.
    AfterEvent,
}

/// One boundary of a flow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Boundary {
    /// The flow, for example `movement.Submit`.
    pub flow: &'static str,
    /// The step of the flow.
    pub step: &'static str,
    /// Where at the step.
    pub moment: Moment,
}

impl Boundary {
    /// The boundary of this step of this flow.
    #[must_use]
    pub const fn new(flow: &'static str, step: &'static str, moment: Moment) -> Self {
        Self { flow, step, moment }
    }
}

/// What a test is told of each boundary that is reached, with the place in the sources.
#[cfg(feature = "crash")]
pub trait Watch: Send + Sync {
    /// The program is at this boundary.
    fn reached(&self, boundary: Boundary, place: &'static Location<'static>);
}

/// Ends the work at one boundary, as a program that is killed there.
#[cfg(feature = "crash")]
#[derive(Debug, Default)]
pub struct StopAt(AtomicU32);

#[cfg(feature = "crash")]
impl StopAt {
    /// Stops at the `nth` boundary from now on, once; 0 for never.
    pub fn arm(&self, nth: u32) {
        self.0.store(nth, Ordering::SeqCst);
    }

    /// Takes the stop back, for work that only prepares; answers what it was.
    pub fn disarm(&self) -> u32 {
        self.0.swap(0, Ordering::SeqCst)
    }
}

#[cfg(feature = "crash")]
impl Watch for StopAt {
    fn reached(&self, boundary: Boundary, _: &'static Location<'static>) {
        let count = |left: u32| left.checked_sub(1);
        if self.0.try_update(Ordering::SeqCst, Ordering::SeqCst, count) == Ok(1) {
            resume_unwind(Box::new(boundary.step));
        }
    }
}

/// The boundaries of a program. It is handed to each flow from outside.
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

    /// Registers that the flow is at this boundary. The one function for it.
    #[cfg_attr(feature = "crash", track_caller)]
    pub fn step_boundary(&self, boundary: Boundary) {
        #[cfg(feature = "crash")]
        if let Some(watch) = &self.watch {
            watch.reached(boundary, Location::caller());
        }
        #[cfg(not(feature = "crash"))]
        let _ = boundary;
    }
}
