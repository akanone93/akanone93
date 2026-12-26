// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The watch: it keeps its own books from the change stream, gives every movement a verdict,
//! says how much of each account is proven, compares what the parts tell, and stops.
//!
//! It uses `proofs` and no code of any module that it watches (SAF-060). Keys, the archive,
//! staff keys and the network stand behind traits.

mod assertion;
mod books;
mod compare;
mod console;
mod cover;
mod decoys;
mod exits;
mod ids;
mod inbound;
mod intake;
mod monitor;
mod person;
mod proof;
mod reactions;
mod report;
mod reversal;
mod run;
mod second_look;
mod sessions;
mod signal;
mod stops;
mod told;
mod verdict;
mod verdicts;

pub use assertion::{Assertion, Site};
pub use console::{Page, SignedIn, StaffList, Staffed};
pub use decoys::Planter;
pub use monitor::MonitoringTarget;
pub use reactions::Hands;
pub use report::{About, Certainty, Line, Report, Section};
pub use run::{Approved, Surroundings};
pub use second_look::{Field, Given, ShownChange};
pub use sessions::Sessions;
pub use stops::{By, Network, StaffSigned};
pub use verdict::Unseal;
pub use verdicts::Verdict;
pub use wallet_receiver::{LiftSigned, Served};

use std::sync::Arc;

use proofs::{CellId, Hash, Keys};
use tokio::sync::Mutex;
use tokio_postgres::Client;
use wallet_verify::roots::{Signer, Stamp};
use wallet_verify::{Archive, Fault};

/// The migrations of the database of the watch.
pub const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_books.sql"),
    include_str!("../migrations/0002_stops.sql"),
    include_str!("../migrations/0003_verdicts.sql"),
    include_str!("../migrations/0004_outside.sql"),
    include_str!("../migrations/0005_reactions.sql"),
    include_str!("../migrations/0006_records.sql"),
    include_str!("../migrations/0007_monitoring.sql"),
    include_str!("../migrations/0008_second_look.sql"),
    include_str!("../migrations/0009_report.sql"),
    include_str!("../migrations/0010_console.sql"),
];

/// The values of the settings of the watch that the program itself applies.
#[derive(Clone, Copy)]
pub struct Settings {
    /// `watch.streamDelay` in ms.
    pub stream_delay: i64,
    /// `watch.silentPart` in ms.
    pub silent_part: i64,
    /// `watch.stopAck` in ms.
    pub stop_ack: i64,
    /// `watch.stopMaxLife` in ms.
    pub stop_max_life: u64,
    /// Stops of persons by software within an hour: `watch.autoStopLimit` as a number.
    pub auto_stop_limit: i64,
    /// Time within which a movement gets its proof, in ms (SAF-010: p99).
    pub proof_wait: i64,
    /// The longer of `watch.recordsKeep` and `watch.proofsKeep`, in ms: proofs travel in the
    /// change stream with everything else.
    pub keep: u64,
    /// Accounts in one batch of the cover: a statement holds at most 1 MiB.
    pub cover_batch: usize,
    /// `watch.decoys` for customers, for each million; never fewer than 20 in all.
    pub decoys_per_million: u64,
    /// `watch.decoys` of every other kind; never fewer than 1.
    pub decoys_other: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            stream_delay: 5_000,
            silent_part: 10_000,
            stop_ack: 3_000,
            stop_max_life: 86_400_000,
            auto_stop_limit: 50,
            proof_wait: 3_000,
            // 13 months.
            keep: 34_214_400_000,
            cover_batch: 5_000,
            decoys_per_million: 50,
            decoys_other: 3,
        }
    }
}

/// What the watch works with.
pub struct Outside<A, S, U> {
    /// The archive.
    pub archive: A,
    /// The signing key of the watch.
    pub signer: S,
    /// Opens sealed proofs with the proof key.
    pub unseal: U,
    /// Who the watch is.
    pub stamp: Stamp,
    /// The keys with which what others have signed is checked.
    pub keys: Keyring,
}

/// The watch's own copy of the keys of the staff.
pub trait StaffKeys {
    /// Whether this person has the right and has signed these bytes.
    fn signed(&self, staff: &str, content: &[u8], signature: &[u8]) -> bool;
}

/// The keys of the instances of the parts, from the release line.
pub trait PartKeys {
    /// Whether this instance of this part has signed these bytes.
    fn signed(&self, part: &str, instance: &str, content: &[u8], signature: &[u8]) -> bool;
}

/// What an instance signs every second: the last record of its chain (proofs §11.2).
#[derive(Clone, Copy)]
pub struct Mark<'a> {
    /// The part.
    pub part: &'a str,
    /// Its instance.
    pub instance: &'a str,
    /// Number of the last record.
    pub seq: u64,
    /// Its hash.
    pub hash: Hash,
    /// When the mark was made, in ms.
    pub at: u64,
    /// Over `mark <part> <instance> <seq> <hash> <at> <cell>`.
    pub signature: &'a [u8],
}

/// The keys of those whose statements the watch believes, each with the identity it must name.
pub struct Keyring {
    /// The own cell.
    pub cell: CellId,
    /// The connector programs.
    pub connectors: (Stamp, Keys),
    /// The watch's own reader of the statements of banks and networks: never a key of a
    /// connector program.
    pub delivery: (Stamp, Keys),
    /// The PIN service.
    pub pins: (Stamp, Keys),
    /// The engine, for instructions.
    pub engine: (Stamp, Keys),
    /// The guard, for permits.
    pub guard: (Stamp, Keys),
    /// The staff.
    pub staff: Arc<dyn StaffKeys + Send + Sync>,
}

/// The watch of one cell.
pub struct Watch<A, S, U> {
    db: Mutex<Client>,
    /// One delivery to the monitoring at a time.
    forwarding: Mutex<()>,
    outside: Outside<A, S, U>,
    settings: Settings,
}

/// The bytes of a text of pairs of hexadecimal digits.
pub(crate) fn hex(text: &str) -> Option<Vec<u8>> {
    let pairs = text.as_bytes().chunks(2);
    pairs
        .map(|p| {
            u8::from_str_radix(core::str::from_utf8(p).ok().filter(|p| p.len() == 2)?, 16).ok()
        })
        .collect()
}

/// The database did not answer or refused: nothing is known.
fn db(_: tokio_postgres::Error) -> Fault {
    Fault::Store
}

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    /// A watch over its database, signed in as `wallet_watch`.
    pub fn new(client: Client, outside: Outside<A, S, U>, settings: Settings) -> Self {
        Self {
            db: Mutex::new(client),
            forwarding: Mutex::new(()),
            outside,
            settings,
        }
    }
}
