// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One entry of a chain, in the form in which the watch reads it.

use proofs::{Hash, Object, Value, Word as _};

/// The largest entry that is read.
const LIMIT: usize = 1 << 20;

/// Bytes that are no entry. It holds nothing of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntryFault;

/// An entry: its number, the hash of the one before, and what is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Number in the chain, from 1 on and without gaps.
    pub seq: u64,
    /// Hash of the entry before; zero before the first.
    pub prev: Hash,
    /// A canonical object.
    pub body: String,
}

fn take(from: &mut Object, name: &str) -> Result<String, EntryFault> {
    match from.take(name) {
        Some(Value::Text(value)) => Ok(value),
        _ => Err(EntryFault),
    }
}

impl Entry {
    /// The written form.
    ///
    /// # Errors
    /// [`EntryFault`] for an entry without a body.
    pub fn write(&self) -> Result<String, EntryFault> {
        let mut object = Object::new();
        let members = [("seq", self.seq.write()), ("prev", self.prev.write())];
        for (name, value) in members.into_iter().chain([("body", self.body.clone())]) {
            object
                .put(name, Value::Text(value))
                .map_err(|_| EntryFault)?;
        }
        Ok(object.write())
    }

    /// Reads the written form and nothing else.
    ///
    /// # Errors
    /// [`EntryFault`].
    pub fn read(text: &str) -> Result<Self, EntryFault> {
        let mut object = Object::read(text.as_bytes(), LIMIT).map_err(|_| EntryFault)?;
        let entry = Self {
            seq: u64::read(&take(&mut object, "seq")?).map_err(|_| EntryFault)?,
            prev: Hash::read(&take(&mut object, "prev")?).map_err(|_| EntryFault)?,
            body: take(&mut object, "body")?,
        };
        object.finish().map_err(|_| EntryFault)?;
        Ok(entry)
    }

    /// The hash that the next entry names.
    ///
    /// # Errors
    /// As [`Entry::write`].
    pub fn hash(&self) -> Result<Hash, EntryFault> {
        Ok(Hash::of(self.write()?.as_bytes()))
    }

    /// The members of the body.
    ///
    /// # Errors
    /// [`EntryFault`].
    pub fn members(&self) -> Result<Object, EntryFault> {
        Object::read(self.body.as_bytes(), LIMIT).map_err(|_| EntryFault)
    }
}
