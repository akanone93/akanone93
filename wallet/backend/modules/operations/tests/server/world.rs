// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template.

use kit_db::Context;
use kit_testdb::TestDb;

pub(crate) struct World {
    pub(crate) db: TestDb,
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(operations::MIGRATIONS).await;
        Self { db }
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("operations", "stf_1")
    }
}
