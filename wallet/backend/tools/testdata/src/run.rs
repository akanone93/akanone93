// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Seed and simulated time of one test run (`VER-032`).

use std::io::Write as _;

/// The seed and the simulated time of a run. A test that holds one and fails prints both,
/// and gets the same run when both are given again.
#[derive(Debug, PartialEq, Eq)]
pub struct Run {
    /// Seed of every source of chance.
    pub seed: u64,
    /// Simulated time in seconds since 1970.
    pub time: u64,
}

/// The seed and time of a run that is given none.
const DEFAULT: (u64, u64) = (1, 1_800_000_000);

impl Run {
    /// A run from the given texts, as `WALLET_SEED` and `WALLET_SIM_TIME` hold them.
    /// An absent text takes the fixed default.
    ///
    /// # Errors
    /// Refuses a text that is not a whole number.
    pub fn read(seed: Option<&str>, time: Option<&str>) -> Result<Self, &'static str> {
        let number = |text: Option<&str>, default: u64| match text {
            Some(text) => text.parse().map_err(|_| "not a whole number"),
            None => Ok(default),
        };
        Ok(Self {
            seed: number(seed, DEFAULT.0)?,
            time: number(time, DEFAULT.1)?,
        })
    }

    /// The line that a failed run prints.
    #[must_use]
    pub fn line(&self) -> String {
        format!("WALLET_SEED={} WALLET_SIM_TIME={}", self.seed, self.time)
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        if std::thread::panicking() {
            // A failed write cannot be reported from a failing test.
            let _lost = writeln!(std::io::stderr(), "failed run: {}", self.line());
        }
    }
}
