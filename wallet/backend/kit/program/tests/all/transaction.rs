// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A stop while a transaction of the database is open.

use std::time::Duration;

use configuration::{MIGRATIONS, Storage};
use kit_contract::{Body, Call, Door, Halted, Module, Operation};
use kit_db::{Cause, Database, Digest};
use kit_program::server::Stopped;
use kit_record::{Journal, Kind, Op, RECORD_MIGRATION, Record};
use kit_testdb::{LIMITS, TestDb, context};

use crate::connections::{OPERATIONS, PURPOSE, World};

/// Writes in a transaction, waits, then completes it.
#[derive(Clone)]
struct Writing(Database);

impl Door for Writing {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, _: &Call, _: &str, request: Body) -> Result<Body, Halted> {
        let journal = Journal::new("staff", [1; 16], Digest::new([9; 32])).unwrap();
        let mut ctx = context(&self.0, "configuration");
        let cause = Cause::operation("config.Record");
        ctx.transaction_boxed(cause, |tx| {
            Box::pin(async move {
                let record = Record::new(Kind::Call, Op::job("test.write"));
                journal.write(tx, Storage, &record).await?;
                tokio::time::sleep(Duration::from_millis(600)).await;
                Ok::<_, kit_db::DbError>(())
            })
        })
        .await
        .unwrap();
        Ok(request)
    }
}

// Verifies: ARC-041.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_during_a_transaction_leaves_all_of_it_or_nothing() {
    let migrations: Vec<_> = [RECORD_MIGRATION]
        .into_iter()
        .chain(MIGRATIONS.iter().copied())
        .collect();
    // The start of the chain and the one record, or nothing at all.
    for (grace, records) in [
        (Duration::from_millis(50), "0"),
        (Duration::from_secs(5), "2"),
    ] {
        let db = TestDb::new(&migrations).await;
        let limit = "SELECT kit.set_record_limit('config', 100, 200)";
        let cause = "SELECT kit.open_cause('test', sha256('a'), 'config.Test', \
            '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        db.psql("postgres", &["BEGIN", cause, limit, "COMMIT"])
            .unwrap();
        let door = Writing(db.open("staff", LIMITS));
        let name = format!("transaction-{records}");
        let mut world = World::with(&name, door, grace).await;
        let source = world.caller("caller", &world.reporting());
        let stop = world.stop.take().unwrap();
        let asked = world.ask(source, Module::Reporting, PURPOSE);
        let stopping = async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            stop.send(()).unwrap();
        };
        let _ = tokio::join!(asked, stopping);
        let cut = usize::from(records == "0");
        assert_eq!((&mut world.server).await.unwrap(), Stopped { cut });
        tokio::time::sleep(Duration::from_millis(700)).await;
        assert_eq!(db.ask("SELECT count(*) FROM config.kit_records"), records);
    }
}
