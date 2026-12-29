// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A database with two modules, and a watch and a monitoring of the test's own.
#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::disallowed_methods,
    reason = "each test program uses a part of the shared helpers; a failed step stops the test; the test reads its surroundings and starts programs"
)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kit_db::{Cause, Context, Digest, Migration, Owner};
use kit_record::{Entry, Journal, LinkFault, Mark, RECORD_MIGRATION, Record, WatchLink};
use kit_testdb::TestDb;
use proofs::Hash;

kit_db::module!(pub(crate) Tickets = "tickets");
kit_db::module!(pub(crate) Small = "small");

pub(crate) const MIGRATIONS: &[Migration] = &[
    RECORD_MIGRATION,
    Migration::new(
        10,
        "0010_things",
        "SELECT kit.add_module('tickets');
         SELECT kit.add_module('small');
         SELECT kit.add_part('maker', '{tickets,small}', '{}');
         SELECT kit.set_record_limit('tickets', 1000000, 2000000);
         SELECT kit.set_record_limit('small', 4, 6);",
    ),
];

pub(crate) fn journal(instance: u8) -> Journal {
    Journal::new("engine", [instance; 16], Digest::new([9; 32])).unwrap()
}

pub(crate) const PATIENCE: Duration = Duration::from_millis(200);

pub(crate) async fn write<M: Owner>(
    ctx: &mut Context,
    module: M,
    journal: Journal,
    records: &[Record],
) -> Result<(), kit_db::DbError> {
    journal
        .write_alone(ctx, module, Cause::operation("tickets.Use"), records)
        .await
}

pub(crate) fn context(db: &TestDb) -> Context {
    db.context("maker", "tickets")
}

/// Answers, refuses, or says nothing.
pub(crate) const UP: u8 = 0;
pub(crate) const DOWN: u8 = 1;
pub(crate) const SILENT: u8 = 2;

type Chains = BTreeMap<String, Vec<Entry>>;
type Marks = Vec<(Mark, Vec<u8>)>;

/// A collector that refuses, as the watch does, whatever does not follow.
#[derive(Clone, Default)]
pub(crate) struct Watch {
    pub(crate) mode: Arc<AtomicU8>,
    pub(crate) chains: Arc<Mutex<Chains>>,
    pub(crate) marks: Arc<Mutex<Marks>>,
}

async fn answer(mode: &AtomicU8) -> Result<(), LinkFault> {
    match mode.load(Ordering::SeqCst) {
        DOWN => Err(LinkFault),
        SILENT => std::future::pending().await,
        _ => Ok(()),
    }
}

impl Watch {
    pub(crate) fn of(&self, chain: &str) -> Vec<Entry> {
        self.chains
            .lock()
            .unwrap()
            .get(chain)
            .cloned()
            .unwrap_or_default()
    }
}

impl WatchLink for Watch {
    async fn head(&self, _: &str, chain: &str) -> Result<(u64, Hash), LinkFault> {
        answer(&self.mode).await?;
        let held = self.of(chain);
        Ok(held
            .last()
            .map_or((0, Hash::from([0; 32])), |e| (e.seq, e.hash().unwrap())))
    }

    async fn take(&self, part: &str, chain: &str, entries: &[Entry]) -> Result<(), LinkFault> {
        answer(&self.mode).await?;
        assert_eq!(part, "engine");
        let mut chains = self.chains.lock().unwrap();
        let held = chains.entry(chain.to_owned()).or_default();
        for entry in entries {
            let (seq, prev) = held
                .last()
                .map_or((0, Hash::from([0; 32])), |e| (e.seq, e.hash().unwrap()));
            if entry.seq != seq + 1 || entry.prev != prev {
                return Err(LinkFault);
            }
            held.push(entry.clone());
        }
        Ok(())
    }

    async fn mark(&self, mark: &Mark, signature: &[u8]) -> Result<(), LinkFault> {
        answer(&self.mode).await?;
        let mut marks = self.marks.lock().unwrap();
        marks.push((mark.clone(), signature.to_vec()));
        Ok(())
    }
}
