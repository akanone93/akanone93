// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The watch: it looks at a cell from outside, keeps the evidence and stops what is wrong.
//!
//! Other modules see [`WatchApi`], its types and [`WatchError`]. Trait, types and the table of
//! operations are generated from `docs/modules/watch.md` and `proto/wallet/v1/watch.proto`.

mod interface;

pub use interface::*;

use kit_errors::codes::watch::Watch;
use kit_ids::Instant;

/// The samples of every operation and refusal: cases of the suite and script of the fake.
pub const CASES: &str = include_str!("../cases.json");

kit_contract::module_errors! {
    /// Why the watch refuses. Nothing is lifted or stopped when it does.
    pub enum WatchError(Watch) {
        /// A lift lacks two valid signatures.
        SecondSignatureMissing = SECOND_SIGNATURE_MISSING;
        /// The waiting time of a lift has not passed.
        LiftWaiting { waits_until: Instant } = LIFT_WAITING;
        /// The signer has no right, or prepared the content.
        SignerNotAllowed = SIGNER_NOT_ALLOWED;
        /// The content changed after the first signature.
        ContentChanged = CONTENT_CHANGED;
        /// Records do not continue the chain.
        ChainRefused = CHAIN_REFUSED;
        /// The range is outside the stored time.
        RangeNotAvailable = RANGE_NOT_AVAILABLE;
        /// The order that is confirmed does not exist.
        OrderUnknown = ORDER_UNKNOWN;
        /// A report for this range is being written.
        ReportRunning = REPORT_RUNNING;
        /// Software has stopped as many persons as it may within an hour.
        StopLimitReached = STOP_LIMIT_REACHED;
    }
}

/// The checks that every implementation of [`WatchApi`] passes, fake or real.
#[cfg(feature = "suite")]
pub mod suite {
    use kit_contract::suite::{Bench, run as run_all};

    use crate::{CASES, OPERATIONS, WatchError};

    /// Runs all checks and returns what was found; an empty list is a pass.
    pub async fn run(bench: &impl Bench) -> Vec<String> {
        run_all::<_, WatchError>(bench, OPERATIONS, CASES, &[]).await
    }
}
