// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Adding a job inside the transaction of the change that asks for it.

use std::fmt::Display;

use kit_db::{At, DbError, Owner, Reason, Tx};

use crate::Plan;
use crate::queries::{AddFailure, AddJob, SettleJob};

/// Adds a job that is due at this moment. The key names the work, for example the ID of an
/// entity or a business day; content is what the job needs besides, IDs and codes only, at most
/// 16 KiB. Answers `false` if a job with this name and key exists or was done within the last 7
/// days: it is never added twice.
///
/// # Errors
/// Every `DbError` of the statement, also for a key with other signs than letters, digits and
/// `:_.-` or more than 100 of them.
pub async fn add<M: Owner>(
    tx: &mut Tx<'_>,
    _: M,
    plan: &Plan,
    key: impl Display,
    content: &[u8],
    due: At,
) -> Result<bool, DbError> {
    let (key, trace) = (key.to_string(), tx.request().trace);
    let values = (plan.name(), key.as_str(), content, trace, due);
    let added = tx.optional::<AddJob<M>>(values).await?;
    Ok(added.is_some())
}

/// Puts work into the list of failed jobs at once, because staff have to look at it. When they
/// repeat it, the job with this plan runs. An entry that stands there already stays as it is.
///
/// # Errors
/// Those of [`add`].
pub async fn report<M: Owner>(
    tx: &mut Tx<'_>,
    _: M,
    plan: &Plan,
    key: impl Display,
    content: &[u8],
    reason: Reason,
) -> Result<bool, DbError> {
    let (key, trace) = (key.to_string(), tx.request().trace);
    let values = (plan.name(), key.as_str(), content, trace, reason.as_str());
    let added = tx.optional::<AddFailure<M>>(values).await?;
    Ok(added.is_some())
}

/// Ends a job whose reason is gone, also one in the list of failed jobs. A holder that still
/// works on it cannot complete. Answers whether there was one.
///
/// # Errors
/// Every `DbError` of the statement.
pub async fn settle<M: Owner>(
    tx: &mut Tx<'_>,
    _: M,
    plan: &Plan,
    key: impl Display,
) -> Result<bool, DbError> {
    let key = key.to_string();
    let ended = tx.run::<SettleJob<M>>((plan.name(), key.as_str()));
    Ok(ended.await? > 0)
}
