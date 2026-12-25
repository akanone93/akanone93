// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The level of the cell (WAL-090): in `safe` nothing is opened, lifted, reactivated or
//! closed. A restriction is always taken and everything stays readable.

use kit_db::{DbError, Tx, Work};
use kit_errors::GeneralError;

use crate::{Fault, Wallets};

/// The level of the cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellLevel {
    /// Everything works.
    Normal,
    /// The watch has tightened; wallets change as before.
    Tightened,
    /// Only what protects money.
    Safe,
}

/// Where the level of the cell is read.
pub trait Levels: Send + Sync {
    /// The level now. Nothing when nobody can tell: that counts as `safe`.
    fn level<'t>(&'t self, tx: &'t mut Tx<'_>) -> Work<'t, Option<CellLevel>, DbError>;
}

/// A level that stays.
impl Levels for CellLevel {
    fn level<'t>(&'t self, _: &'t mut Tx<'_>) -> Work<'t, Option<CellLevel>, DbError> {
        let level = *self;
        Box::pin(async move { Ok(Some(level)) })
    }
}

/// Until the level is connected nobody knows it.
pub(crate) struct NoLevels;

impl Levels for NoLevels {
    fn level<'t>(&'t self, _: &'t mut Tx<'_>) -> Work<'t, Option<CellLevel>, DbError> {
        Box::pin(async { Ok(None) })
    }
}

impl Wallets {
    /// `ReducedService` in `safe` and while the level is not known.
    pub(crate) async fn not_reduced(&self, tx: &mut Tx<'_>) -> Result<(), Fault> {
        match self.levels.level(tx).await? {
            Some(CellLevel::Normal | CellLevel::Tightened) => Ok(()),
            Some(CellLevel::Safe) | None => Err(Fault::General(GeneralError::ReducedService)),
        }
    }
}
