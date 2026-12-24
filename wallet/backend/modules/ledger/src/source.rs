// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Reading in a transaction that only reads and in one that also writes.

use kit_db::{DbError, Query, Rx, Tx};

/// The transaction in which something is read: one that only reads, or that of a caller who
/// also changes something and has to see the own changes.
pub enum Source<'a, 'env> {
    /// One that only reads.
    Reading(&'a mut Rx<'env>),
    /// One that also writes.
    Writing(&'a mut Tx<'env>),
}

impl<'a, 'env> From<&'a mut Rx<'env>> for Source<'a, 'env> {
    fn from(rx: &'a mut Rx<'env>) -> Self {
        Self::Reading(rx)
    }
}

impl<'a, 'env> From<&'a mut Tx<'env>> for Source<'a, 'env> {
    fn from(tx: &'a mut Tx<'env>) -> Self {
        Self::Writing(tx)
    }
}

impl Source<'_, '_> {
    pub(crate) async fn all<Q: Query>(
        &mut self,
        params: Q::Params<'_>,
    ) -> Result<Vec<Q::Row>, DbError> {
        match self {
            Self::Reading(rx) => rx.all::<Q>(params).await,
            Self::Writing(tx) => tx.all::<Q>(params).await,
        }
    }

    pub(crate) async fn optional<Q: Query>(
        &mut self,
        params: Q::Params<'_>,
    ) -> Result<Option<Q::Row>, DbError> {
        match self {
            Self::Reading(rx) => rx.optional::<Q>(params).await,
            Self::Writing(tx) => tx.optional::<Q>(params).await,
        }
    }
}
