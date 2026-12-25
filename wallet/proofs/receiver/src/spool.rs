// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The records of an instance, kept until the watch has stored them, and sent in order
//! (SAF-004). Nothing is ever dropped for age or room: a part whose store is full stops.

use proofs::Hash;
use wallet_verify::{Entry, Fault, start};

/// The durable store of one instance. What `append` has answered survives a restart.
pub trait RecordStore {
    /// Stores record `seq` durably.
    ///
    /// # Errors
    /// [`Fault::Store`].
    fn append(&mut self, seq: u64, bytes: &[u8]) -> Result<(), Fault>;

    /// Record `seq`, if it is still kept.
    ///
    /// # Errors
    /// [`Fault::Store`].
    fn read(&self, seq: u64) -> Result<Option<Vec<u8>>, Fault>;

    /// Number of the last record stored, 0 before the first.
    ///
    /// # Errors
    /// [`Fault::Store`].
    fn last(&self) -> Result<u64, Fault>;

    /// Number and hash of the last record that the watch has, if one was noted.
    ///
    /// # Errors
    /// [`Fault::Store`].
    fn acknowledged(&self) -> Result<Option<(u64, Hash)>, Fault>;

    /// Notes that the watch has everything up to `seq`; only those records may then be removed.
    ///
    /// # Errors
    /// [`Fault::Store`].
    fn acknowledge(&mut self, seq: u64, hash: Hash) -> Result<(), Fault>;
}

/// Why a record is not taken. The part must not go on with the work that the record is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SpoolError {
    /// The store is full of records that the watch does not have yet.
    Full,
    /// The room is less than a day of records.
    TooSmall,
    /// The store or the chain is not as it should be.
    Fault(Fault),
}

impl core::fmt::Display for SpoolError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(self, f)
    }
}

impl core::error::Error for SpoolError {}

impl From<Fault> for SpoolError {
    fn from(fault: Fault) -> Self {
        Self::Fault(fault)
    }
}

/// The chain of records of one instance on its way to the watch.
pub struct Spool<S> {
    store: S,
    head: (u64, Hash),
    sent: (u64, Hash),
    room: u64,
}

fn entry(store: &impl RecordStore, seq: u64) -> Result<Entry, Fault> {
    let bytes = store.read(seq)?.ok_or(Fault::Missing)?;
    let entry = Entry::read(&bytes)?;
    if entry.seq == seq {
        Ok(entry)
    } else {
        Err(Fault::Broken)
    }
}

impl<S: RecordStore> Spool<S> {
    /// Opens the store with room for `room` records that the watch does not have yet.
    /// `a_day` is the number that the part writes in 24 h at its highest rate.
    ///
    /// # Errors
    /// [`SpoolError::TooSmall`] for less room than a day; a fault of the store.
    pub fn open(store: S, room: u64, a_day: u64) -> Result<Self, SpoolError> {
        if room < a_day || room == 0 {
            return Err(SpoolError::TooSmall);
        }
        let sent = store.acknowledged()?.unwrap_or((0, start()));
        let last = store.last()?;
        let head = if last > sent.0 {
            (last, entry(&store, last)?.hash()?)
        } else {
            sent
        };
        Ok(Self {
            store,
            head,
            sent,
            room,
        })
    }

    /// Whether another record can be taken. A part asks before it begins work.
    #[must_use]
    pub fn has_room(&self) -> bool {
        self.head.0.saturating_sub(self.sent.0) < self.room
    }

    /// Number and hash of the last record, for the mark of every second.
    #[must_use]
    pub const fn head(&self) -> (u64, Hash) {
        self.head
    }

    /// Takes the next record.
    ///
    /// # Errors
    /// [`SpoolError::Full`] or a fault; then nothing is taken.
    pub fn push(&mut self, body: String) -> Result<u64, SpoolError> {
        if !self.has_room() {
            return Err(SpoolError::Full);
        }
        let next = Entry::after(self.head, body)?;
        let hash = next.hash()?;
        self.store.append(next.seq, next.write()?.as_bytes())?;
        self.head = (next.seq, hash);
        Ok(next.seq)
    }

    /// The oldest records that the watch does not have, at most `most`, in their order.
    ///
    /// # Errors
    /// A fault of the store.
    pub fn unsent(&self, most: usize) -> Result<Vec<Entry>, SpoolError> {
        let mut all = Vec::new();
        let mut seq = self.sent.0;
        while seq < self.head.0 && all.len() < most {
            seq = seq.checked_add(1).ok_or(Fault::Form)?;
            all.push(entry(&self.store, seq)?);
        }
        Ok(all)
    }

    /// The watch has said which record it holds last. Only a record of this chain is believed.
    ///
    /// # Errors
    /// [`Fault::Broken`] for another chain or a record that was never written; then nothing is
    /// released.
    pub fn stored(&mut self, seq: u64, hash: Hash) -> Result<(), SpoolError> {
        // An answer that comes late says less than is known and changes nothing.
        if seq < self.sent.0 {
            return Ok(());
        }
        let ours = if seq == self.sent.0 {
            self.sent.1
        } else if seq <= self.head.0 {
            entry(&self.store, seq)?.hash()?
        } else {
            return Err(Fault::Broken.into());
        };
        if ours != hash {
            return Err(Fault::Broken.into());
        }
        self.store.acknowledge(seq, hash)?;
        self.sent = (seq, hash);
        Ok(())
    }
}
