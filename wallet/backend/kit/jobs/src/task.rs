// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A job in the hands of its present holder.

use kit_db::{At, DbError, Owner, RowId, Tx};

use crate::queries::{FinishJob, HoldJob};

/// A job that this program holds for a time. Its fence is higher than that of every holder
/// before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub(crate) id: RowId,
    pub(crate) key: String,
    pub(crate) content: Vec<u8>,
    pub(crate) attempt: u32,
    pub(crate) fence: i64,
}

impl Task {
    /// The key that names the work.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// What the job was given.
    #[must_use]
    pub fn content(&self) -> &[u8] {
        &self.content
    }

    /// The number of this attempt, starting at 1.
    #[must_use]
    pub const fn attempt(&self) -> u32 {
        self.attempt
    }

    /// The fencing number. A system that is asked by the job can refuse a lower one than it has
    /// seen.
    #[must_use]
    pub const fn fence(&self) -> i64 {
        self.fence
    }

    /// Completes the job in the transaction of its work. If somebody else holds the job now, the
    /// transaction cannot be completed, so the work of a former holder has no effect.
    ///
    /// # Errors
    /// `Replaced`, which the work has to pass on, and every `DbError` of the statement.
    pub async fn finish<M: Owner>(&self, tx: &mut Tx<'_>, _: M) -> Result<(), DbError> {
        let finished = tx.run::<FinishJob<M>>((self.id, self.fence)).await?;
        tx.only_if(finished == 1)
    }

    /// Keeps the job until this moment, in a transaction that does a part of the work. Without
    /// it, a job with several transactions could be taken over between them unnoticed.
    ///
    /// # Errors
    /// Those of [`finish`](Self::finish).
    pub async fn hold<M: Owner>(&self, tx: &mut Tx<'_>, _: M, until: At) -> Result<(), DbError> {
        let held = tx.run::<HoldJob<M>>((self.id, self.fence, until)).await?;
        tx.only_if(held == 1)
    }
}
