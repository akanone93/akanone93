// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template.

use kit_db::Context;
use kit_testdb::TestDb;
use savings::SavingsModule;

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) module: SavingsModule,
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(savings::MIGRATIONS).await;
        Self {
            db,
            module: SavingsModule,
        }
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("savings", "stf_1")
    }
}
