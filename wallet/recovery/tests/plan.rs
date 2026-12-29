// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The clean room: what a new cell takes, and what it refuses.

#![allow(
    clippy::disallowed_types,
    clippy::disallowed_methods,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unused_async_trait_impl,
    clippy::unused_self,
    clippy::format_collect,
    reason = "tests may stop"
)]

#[allow(dead_code, reason = "only a part of the old cell is used here")]
#[path = "support/cell.rs"]
mod cell;
#[allow(dead_code, reason = "only a part of the new cell is used here")]
#[path = "support/newcell.rs"]
mod newcell;
#[allow(dead_code, reason = "only a part is used here")]
mod support;

use cell::{DATABASE, Memory, Old, opening, public};
use proofs::Hash;
use support::CELL;
use wallet_recovery::Fault;
use wallet_recovery::plan::Source::{Archive as Held, Ceremony, OldCell, ReleaseLine};
use wallet_recovery::plan::Taken::{Data, Keys, MachineConfiguration, Programs, Proofs, Scripts};
use wallet_recovery::plan::{Check, Origins, PLAN, Taken, admit};
use wallet_recovery::witnessed::read;
use wallet_verify::Archive;

const NEW: &str = "cel_01jv0000000000000000000009";

/// The release line lists `program` and `script`; the new ceremony made `new key`, and also a
/// key that the old cell had.
struct Lines;

impl Origins for Lines {
    fn released(&self, taken: Taken, digest: Hash) -> Result<bool, Fault> {
        let listed = match taken {
            Taken::Programs => b"program".as_slice(),
            Taken::Scripts => b"script",
            Taken::MachineConfiguration => b"machines",
            _ => b"",
        };
        Ok(digest == Hash::of(listed))
    }
    fn made_for(&self, new_cell: &str, digest: Hash) -> Result<bool, Fault> {
        let made = [Hash::of(b"new key"), Hash::of(b"old key")];
        Ok(new_cell == NEW && made.contains(&digest))
    }
    fn had_by_old_cell(&self, digest: Hash) -> Result<bool, Fault> {
        Ok(digest == Hash::of(b"old key"))
    }
}

// Verifies: RCV-004.
#[test]
fn only_what_the_plan_allows_and_the_roots_cover_is_taken() {
    let mut old = Old::new(Memory::default());
    old.tx(&opening()[..2]);
    let last = old.seal(CELL);
    // Written after the last root: nothing has compared it.
    old.tx(&opening()[2..3]);
    let databases = [DATABASE.to_owned()];
    let witnessed = read(&old.archive, &public(CELL), last, &databases).unwrap();
    assert_eq!(witnessed.changes.len(), 3, "read, but not covered");
    let entry = |n| old.archive.get(DATABASE, n).unwrap().unwrap();
    let take = |taken, from, bytes: &[u8]| {
        admit((taken, from), bytes, NEW, &Lines, &witnessed).map(|step| step.check)
    };
    assert_eq!(take(Programs, ReleaseLine, b"program"), Ok(Check::Released));
    assert_eq!(take(Scripts, ReleaseLine, b"script"), Ok(Check::Released));
    let machines = take(MachineConfiguration, ReleaseLine, b"machines");
    assert_eq!(machines, Ok(Check::Released));
    assert_eq!(take(Keys, Ceremony, b"new key"), Ok(Check::NewCeremony));
    for from in [Held, OldCell] {
        for taken in [Data, Proofs] {
            assert_eq!(take(taken, from, &entry(1)), Ok(Check::UnderRoot));
            let mut changed = entry(1);
            changed.push(b' ');
            assert_eq!(take(taken, from, &changed), Err(Fault::Closed));
            assert_eq!(take(taken, from, &entry(3)), Err(Fault::Closed));
        }
    }
    let refused = [
        // The very same program, taken from a machine of the old cell.
        (Programs, OldCell, b"program".as_slice()),
        (Scripts, OldCell, b"script"),
        (MachineConfiguration, OldCell, b"machines"),
        (Keys, OldCell, b"new key"),
        (Keys, Ceremony, b"old key"),
        (Keys, Ceremony, b"another key"),
        (Programs, ReleaseLine, b"script"),
        (Programs, Held, b"program"),
        (Data, ReleaseLine, b"program"),
    ];
    for (taken, from, bytes) in refused {
        let got = take(taken, from, bytes);
        assert_eq!(got, Err(Fault::Closed), "{taken:?} {from:?}");
    }
    // No row of the plan takes anything from the old cell as it is.
    assert!(PLAN.iter().all(|step| step.from != OldCell));
}
