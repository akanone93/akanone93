// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The moment until which a caller waits.

use std::future::Future;
use std::time::Duration;

use tokio::time::{Instant, timeout_at};

use crate::DbError;

/// The end of the time that a request has. Every function that waits takes one; nothing waits
/// longer, and a later step never gets more time than an earlier one.
#[derive(Debug, Clone, Copy)]
pub struct Deadline(Instant);

impl Deadline {
    /// A deadline after this time from now.
    #[must_use]
    #[expect(
        clippy::disallowed_methods,
        reason = "waiting is measured by the timer of the run time, which a test can hold still"
    )]
    pub fn after(time: Duration) -> Self {
        let now = Instant::now();
        Self(now.checked_add(time).unwrap_or(now))
    }

    /// The time that is left, or `TooLate`.
    #[expect(
        clippy::disallowed_methods,
        reason = "waiting is measured by the timer of the run time, which a test can hold still"
    )]
    pub(crate) fn remaining(self) -> Result<Duration, DbError> {
        let left = self.0.saturating_duration_since(Instant::now());
        if left.is_zero() {
            Err(DbError::TooLate)
        } else {
            Ok(left)
        }
    }

    /// Waits for the work, but drops it and answers `TooLate` when the time is over.
    ///
    /// # Errors
    /// `TooLate`.
    pub async fn limit<T>(self, work: impl Future<Output = T>) -> Result<T, DbError> {
        timeout_at(self.0, work).await.map_err(|_| DbError::TooLate)
    }
}
