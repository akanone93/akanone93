// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A part keeps its records while the watch is away, sends them in order and stops when full.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    missing_docs,
    reason = "a failed step stops the test; the test knows the shape of its data; test programs have no public interface"
)]

use std::collections::BTreeMap;

use proofs::Hash;
use wallet_receiver::{RecordStore, Spool, SpoolError};
use wallet_verify::{Fault, start};

#[derive(Default)]
struct Memory {
    records: BTreeMap<u64, Vec<u8>>,
    noted: Option<(u64, Hash)>,
}

impl RecordStore for &mut Memory {
    fn append(&mut self, seq: u64, bytes: &[u8]) -> Result<(), Fault> {
        self.records.insert(seq, bytes.to_vec());
        Ok(())
    }
    fn read(&self, seq: u64) -> Result<Option<Vec<u8>>, Fault> {
        Ok(self.records.get(&seq).cloned())
    }
    fn last(&self) -> Result<u64, Fault> {
        Ok(self.records.keys().next_back().copied().unwrap_or(0))
    }
    fn acknowledged(&self) -> Result<Option<(u64, Hash)>, Fault> {
        Ok(self.noted)
    }
    fn acknowledge(&mut self, seq: u64, hash: Hash) -> Result<(), Fault> {
        self.noted = Some((seq, hash));
        self.records = self.records.split_off(&seq.saturating_add(1));
        Ok(())
    }
}

// Verifies: SAF-004.
#[test]
fn records_wait_in_order_survive_a_restart_and_a_full_store_stops_the_part() {
    let mut memory = Memory::default();
    assert!(matches!(
        Spool::open(&mut memory, 2, 3),
        Err(SpoolError::TooSmall)
    ));
    let mut spool = Spool::open(&mut memory, 3, 3).unwrap();
    for body in ["a", "b", "c"] {
        spool.push(body.to_owned()).unwrap();
    }
    assert!(!spool.has_room());
    assert_eq!(spool.push("d".to_owned()), Err(SpoolError::Full));
    let head = spool.head();
    let mut spool = Spool::open(&mut memory, 3, 3).unwrap();
    assert_eq!(spool.head(), head);
    let waiting = spool.unsent(10).unwrap();
    let bodies: Vec<_> = waiting.iter().map(|e| e.body.as_str()).collect();
    assert_eq!(bodies, ["a", "b", "c"]);
    let broken = Err(SpoolError::Fault(Fault::Broken));
    assert_eq!(spool.stored(2, start()), broken, "another chain");
    assert_eq!(spool.stored(9, head.1), broken, "never written");
    assert!(!spool.has_room());
    let second = waiting[1].hash().unwrap();
    spool.stored(2, second).unwrap();
    assert_eq!(spool.stored(1, waiting[0].hash().unwrap()), Ok(()));
    assert_eq!(spool.push("d".to_owned()), Ok(4));
    assert_eq!(spool.unsent(1).unwrap()[0].body, "c");
}
