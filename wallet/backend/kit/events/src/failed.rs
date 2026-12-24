// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The list of failed deliveries, for staff.

use kit_db::{At, DbError, Owner, RowId, Rx, Tx};

use crate::queries::{FindFailed, RepeatFailed};

/// An event that a subscriber has not got after the last attempt. Later events of the same
/// subject wait behind it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedDelivery {
    /// Who has not got it.
    pub subscriber: String,
    /// The entity it is about.
    pub subject: String,
    /// The event.
    pub event: RowId,
    /// Its type.
    pub kind: String,
    /// How often it was tried.
    pub attempts: i32,
    /// The code of the last result.
    pub reason: String,
    /// Since when it stands here.
    pub since: At,
    /// Up to how many events of the subject wait, this one included.
    pub waiting: i64,
}

/// The place in the list after which a page starts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct After {
    subscriber: String,
    subject: String,
}

impl After {
    /// The page after this entry.
    #[must_use]
    pub fn entry(entry: &FailedDelivery) -> Self {
        Self {
            subscriber: entry.subscriber.clone(),
            subject: entry.subject.clone(),
        }
    }
}

/// The failed deliveries of a module, at most 100 for each page, ordered by subscriber and
/// subject. `After::default()` gives the first page.
///
/// # Errors
/// Every `DbError` of the statement.
pub async fn failed<M: Owner>(
    rx: &mut Rx<'_>,
    _: M,
    after: &After,
) -> Result<Vec<FailedDelivery>, DbError> {
    let values = (after.subscriber.as_str(), after.subject.as_str());
    let rows = rx.all::<FindFailed<M>>(values).await?;
    Ok(rows
        .into_iter()
        .map(
            |(subscriber, subject, event, kind, attempts, reason, since, waiting)| FailedDelivery {
                subscriber,
                subject,
                event,
                kind,
                attempts,
                reason,
                since,
                waiting,
            },
        )
        .collect())
}

/// Tries the failed event of one subject again, with all its attempts, and then the events that
/// wait behind it. Answers whether it stood in the list.
///
/// # Errors
/// Every `DbError`; `LockOrder` if the transaction already holds a lock.
pub async fn repeat<M: Owner>(
    tx: &mut Tx<'_>,
    _: M,
    subscriber: &str,
    subject: &str,
) -> Result<bool, DbError> {
    let repeated = tx.take::<RepeatFailed<M>>((subscriber, Some(subject)));
    Ok(!repeated.await?.is_empty())
}

/// The same for every subject of a subscriber, at most 1000 at once. Returns how many.
///
/// # Errors
/// Every `DbError`; `LockOrder` if the transaction already holds a lock.
pub async fn repeat_all<M: Owner>(
    tx: &mut Tx<'_>,
    _: M,
    subscriber: &str,
) -> Result<usize, DbError> {
    let repeated = tx.take::<RepeatFailed<M>>((subscriber, None));
    Ok(repeated.await?.len())
}
