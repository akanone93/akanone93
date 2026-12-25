// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database of its own for each test, made from the template.

use agents::AgentModule;
use kit_db::Context;
use kit_testdb::TestDb;

pub(crate) struct World {
    pub(crate) db: TestDb,
    pub(crate) module: AgentModule,
}

impl World {
    pub(crate) async fn new() -> Self {
        let db = TestDb::new(agents::MIGRATIONS).await;
        Self {
            db,
            module: AgentModule,
        }
    }

    /// Connections that sign in as the module does.
    pub(crate) fn context(&self) -> Context {
        self.db.context("agents", "stf_1")
    }

    #[expect(clippy::unused_self, reason = "nothing is built that changes")]
    pub(crate) fn effects(&self) -> usize {
        0
    }
}
