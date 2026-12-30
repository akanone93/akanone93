// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Adding a job inside the transaction of the change that asks for it.

use std::collections::BTreeMap;
use std::fmt::Display;

use kit_db::{At, DbError, Owner, Reason, Tx};

use crate::Plan;
use crate::queries::{AddFailure, AddFailures, AddJob, FindJob, SettleJob, TouchJob};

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

/// The same as [`report`] for several keys with one statement, without content. Returns how many
/// entries are new or have gone back into the list.
///
/// # Errors
/// Those of [`add`].
pub async fn report_all<M: Owner>(
    tx: &mut Tx<'_>,
    _: M,
    plan: &Plan,
    entries: &BTreeMap<String, Reason>,
) -> Result<usize, DbError> {
    if entries.is_empty() {
        return Ok(0);
    }
    let trace = tx.request().trace;
    let keys: Vec<&str> = entries.keys().map(String::as_str).collect();
    let reasons: Vec<&str> = entries.values().map(|reason| reason.as_str()).collect();
    let values = (plan.name(), trace, keys.as_slice(), reasons.as_slice());
    Ok(tx.all::<AddFailures<M>>(values).await?.len())
}

/// What the job with this name and key was given, and whether it is done. A job that has been
/// done for more than 7 days may be gone.
///
/// # Errors
/// Every `DbError` of the statement.
pub async fn find<M: Owner>(
    tx: &mut Tx<'_>,
    _: M,
    plan: &Plan,
    key: impl Display,
) -> Result<Option<(Vec<u8>, bool)>, DbError> {
    let key = key.to_string();
    let job = tx
        .optional::<FindJob<M>>((plan.name(), key.as_str()))
        .await?;
    Ok(job.map(|(content, state)| (content, state == "done")))
}

/// Holds a job that is not done until the end of the transaction, so that nobody ends it in the
/// meantime. Answers whether there is one.
///
/// # Errors
/// Every `DbError` of the statement.
pub async fn touch<M: Owner>(
    tx: &mut Tx<'_>,
    _: M,
    plan: &Plan,
    key: impl Display,
) -> Result<bool, DbError> {
    let key = key.to_string();
    let held = tx.run::<TouchJob<M>>((plan.name(), key.as_str()));
    Ok(held.await? > 0)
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
