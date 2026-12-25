// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template.

use kit_db::Context;
use kit_testdb::TestDb;
use lending::LendingModule;

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) module: LendingModule,
}

impl World {
    pub(crate) async fn staged(given: &str) -> Self {
        let db = TestDb::new(lending::MIGRATIONS).await;
        assert!(given.len() < 200);
        Self {
            db,
            module: LendingModule,
        }
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("lending", "stf_1")
    }

    /// How many answers the module has kept.
    pub(crate) fn stored(&self) -> usize {
        let count = self.db.ask("SELECT count(*) FROM lending.request");
        count.parse().unwrap()
    }
}
