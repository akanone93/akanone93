// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The nonce of a pass counts once, noted in the database of the part that changes something,
//! in the transaction of the change. Two programs of a part share that database.

use kit_contract::Operation;
use kit_db::{At, DbError, IdempotencyKey, Migration, Owner, RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::Instant;

use crate::passed::Passed;

/// The table of used passes in every module. It comes after the migrations of the kit.
pub const PASS_MIGRATION: Migration = Migration::new(
    6,
    "0006_passes",
    include_str!("../migrations/0006_passes.sql"),
);

kit_db::shared_queries! {
    list = pass_checks;
    /// Notes a pass.
    write UsePass = "queries/use_pass.sql": (RowId, RowId, &'a str, RowId, At) -> ();
    /// The key under which a pass was noted.
    read FindPass = "queries/find_pass.sql": (RowId, RowId, &'a str) -> (RowId);
    /// Removes old passes.
    take ForgetPasses = "queries/forget_passes.sql": (At) -> (RowId);
}

/// Why a change under a pass did not start.
#[derive(Debug, PartialEq, Eq)]
pub enum UseFault {
    /// The pass was used before.
    Used,
    /// The database did not do it.
    Database(DbError),
}

impl From<DbError> for UseFault {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

impl UseFault {
    /// `WLT-0003` for a pass that was used; a database error stays itself.
    #[must_use]
    pub const fn general(&self) -> Option<GeneralError> {
        match self {
            Self::Used => Some(GeneralError::NotAuthenticated),
            Self::Database(_) => None,
        }
    }
}

/// Notes in the transaction of a change that this pass has led to it. Does nothing for an
/// operation that changes nothing. The part that is asked for the operation of the pass itself
/// accepts the nonce once. A part that is called below it accepts it again only with the same
/// key, as the repeat of one step.
///
/// # Errors
/// [`UseFault::Used`], and what the database says.
pub async fn record<M: Owner>(
    tx: &mut Tx<'_>,
    _: M,
    passed: &Passed,
    operation: &Operation,
    key: IdempotencyKey,
) -> Result<(), UseFault> {
    if !operation.changes() {
        return Ok(());
    }
    let session = RowId::new(passed.row());
    let nonce = RowId::new(passed.nonce());
    let name = operation.full_name;
    let until = Instant::from_unix_millis(passed.until()).map_err(|_| UseFault::Used)?;
    if let Some((first, last, until)) = passed.signed() {
        // What two persons have signed leads to one change, and to its repeat under one key.
        let (first, last) = (RowId::new(first), RowId::new(last));
        let until = Instant::from_unix_millis(until).map_err(|_| UseFault::Used)?;
        let values = (first, last, name, key.row(), At(until));
        if tx.run::<UsePass<M>>(values).await? != 1 {
            let found = tx.optional::<FindPass<M>>((first, last, name)).await?;
            if found.is_none_or(|(before,)| before != key.row()) {
                return Err(UseFault::Used);
            }
        }
    }
    let values = (session, nonce, name, key.row(), At(until));
    if tx.run::<UsePass<M>>(values).await? == 1 {
        return Ok(());
    }
    if passed.operation() == name {
        return Err(UseFault::Used);
    }
    let found = tx.optional::<FindPass<M>>((session, nonce, name)).await?;
    match found {
        Some((before,)) if before == key.row() => Ok(()),
        _ => Err(UseFault::Used),
    }
}

/// Removes the passes of a module that have ended.
///
/// # Errors
/// What the database says.
pub async fn forget_passes<M: Owner>(
    tx: &mut Tx<'_>,
    _: M,
    now: Instant,
) -> Result<usize, DbError> {
    Ok(tx.take::<ForgetPasses<M>>((At(now),)).await?.len())
}
