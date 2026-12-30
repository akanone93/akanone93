// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The list of failed jobs, for staff.

use kit_db::{At, DbError, Owner, RowId, Rx, Tx};

use crate::queries::{FindFailed, RepeatFailed};

/// Work that needs a person: its last attempt did not succeed, or it was reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedJob {
    /// The job.
    pub id: RowId,
    /// Its name.
    pub name: String,
    /// The key that names the work.
    pub key: String,
    /// How often it was tried since it was last put to work.
    pub attempts: i32,
    /// The code of the last result.
    pub reason: String,
    /// Since when it stands here.
    pub since: At,
}

/// The failed jobs of a module, at most 100 for each page, oldest first. `None` gives the first
/// page, the ID of the last entry the next one.
///
/// # Errors
/// Every `DbError` of the statement.
pub async fn failed<M: Owner>(
    rx: &mut Rx<'_>,
    _: M,
    after: Option<RowId>,
) -> Result<Vec<FailedJob>, DbError> {
    let after = after.unwrap_or(RowId::new([0; 16]));
    let rows = rx.all::<FindFailed<M>>((after,)).await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, key, attempts, reason, since)| FailedJob {
            id,
            name,
            key,
            attempts,
            reason,
            since,
        })
        .collect())
}

/// Tries one failed job again, with all its attempts. Answers whether it stood in the list.
///
/// # Errors
/// Every `DbError`; `LockOrder` if the transaction already holds a lock.
pub async fn repeat<M: Owner>(tx: &mut Tx<'_>, _: M, id: RowId) -> Result<bool, DbError> {
    let repeated = tx.take::<RepeatFailed<M>>((Some(id), None));
    Ok(!repeated.await?.is_empty())
}

/// The same for every failed job with this name, at most 1000 at once. Returns how many.
///
/// # Errors
/// Every `DbError`; `LockOrder` if the transaction already holds a lock.
pub async fn repeat_all<M: Owner>(tx: &mut Tx<'_>, _: M, name: &str) -> Result<usize, DbError> {
    let repeated = tx.take::<RepeatFailed<M>>((None, Some(name)));
    Ok(repeated.await?.len())
}
