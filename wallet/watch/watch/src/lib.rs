// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The watch: it keeps its own books from the change stream, gives every movement a verdict,
//! says how much of each account is proven, compares what the parts tell, and stops.
//!
//! It uses `proofs` and no code of any module that it watches (SAF-060). Keys, the archive,
//! staff keys and the network stand behind traits.

mod books;
mod compare;
mod cover;
mod ids;
mod intake;
mod stops;
mod verdict;

pub use stops::{By, Network, StaffKeys, StaffSigned};
pub use verdict::Unseal;

use proofs::Keys;
use tokio::sync::Mutex;
use tokio_postgres::Client;
use wallet_verify::roots::{Signer, Stamp};
use wallet_verify::{Archive, Fault};

/// The migrations of the database of the watch.
pub const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_books.sql"),
    include_str!("../migrations/0002_stops.sql"),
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
    /// The keys of the connector programs and their identity.
    pub connectors: (Stamp, Keys),
}

/// The watch of one cell.
pub struct Watch<A, S, U> {
    db: Mutex<Client>,
    outside: Outside<A, S, U>,
    settings: Settings,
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
            outside,
            settings,
        }
    }
}
