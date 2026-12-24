// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The sealed proof that the watch needs for a movement.

use crate::{DbError, RowId, Tx};

impl Tx<'_> {
    /// Hands the proof of a movement, sealed to the proof key of the watch, to the change stream,
    /// in the transaction of the cause that rests on it. One movement has one proof. Only a part
    /// that writes movements may call this; the database refuses every other one.
    ///
    /// # Errors
    /// Every `DbError` of the statement, also for a second proof of the movement and for bytes
    /// that are too short or too long to be a sealed proof. After an error the transaction
    /// cannot be completed.
    pub async fn seal_proof(&mut self, movement: RowId, sealed: &[u8]) -> Result<(), DbError> {
        self.session.seal_proof(movement, sealed).await
    }
}
