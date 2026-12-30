// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the tap, the watch and everybody who checks the watch agree on: chains of entries and
//! the archive that only adds (SAF-001, SAF-024, RCV-014).

pub mod roots;

use std::fs;
use std::io::{ErrorKind, Write as _};
use std::path::PathBuf;

use proofs::{Hash, Object, Value, Word as _};

/// Why something is not accepted. No variant holds content, so it can stand in a log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The bytes do not have the form.
    Form,
    /// A number is missing.
    Missing,
    /// A number is there with another content.
    Twice,
    /// The entry does not follow the one before.
    Broken,
    /// A signature or a statement is not valid.
    Signature,
    /// The store did not answer. Nothing is known.
    Store,
}

impl core::fmt::Display for Fault {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(self, f)
    }
}

impl core::error::Error for Fault {}

/// The hash before the first entry of a chain.
#[must_use]
pub fn start() -> Hash {
    Hash::from([0; 32])
}

/// The largest entry that is read.
pub const ENTRY_LIMIT: usize = 1 << 20;

/// One entry of the chain of one sender.
#[derive(Clone, PartialEq, Eq)]
pub struct Entry {
    /// Number in the chain, from 1 on and without gaps.
    pub seq: u64,
    /// Hash of the entry before.
    pub prev: Hash,
    /// What was told: a canonical object.
    pub body: String,
}

/// Puts a member into a canonical object; an empty text is left out.
///
/// # Errors
/// [`Fault::Form`] if the name is there already.
pub fn put(into: &mut Object, name: &str, value: impl Into<String>) -> Result<(), Fault> {
    let value = value.into();
    if value.is_empty() {
        return Ok(());
    }
    into.put(name, Value::Text(value)).map_err(|_| Fault::Form)
}

/// Takes a text member out of a canonical object.
///
/// # Errors
/// [`Fault::Form`] if it is absent or a list.
pub fn text(from: &mut Object, name: &str) -> Result<String, Fault> {
    match from.take(name) {
        Some(Value::Text(value)) => Ok(value),
        _ => Err(Fault::Form),
    }
}

/// Takes a number out of a canonical object.
///
/// # Errors
/// [`Fault::Form`] if it is absent or no number in its one written form.
pub fn number(from: &mut Object, name: &str) -> Result<u64, Fault> {
    u64::read(&text(from, name)?).map_err(|_| Fault::Form)
}

impl Entry {
    /// The entry that follows `head`, which is the number and hash of the last one.
    ///
    /// # Errors
    /// [`Fault::Form`] if the numbers are used up.
    pub fn after(head: (u64, Hash), body: String) -> Result<Self, Fault> {
        let seq = head.0.checked_add(1).ok_or(Fault::Form)?;
        Ok(Self {
            seq,
            prev: head.1,
            body,
        })
    }

    /// The written form.
    ///
    /// # Errors
    /// [`Fault::Form`] for an entry without a body.
    pub fn write(&self) -> Result<String, Fault> {
        if self.body.is_empty() {
            return Err(Fault::Form);
        }
        let mut object = Object::new();
        put(&mut object, "seq", self.seq.write())?;
        put(&mut object, "prev", self.prev.write())?;
        put(&mut object, "body", self.body.clone())?;
        Ok(object.write())
    }

    /// Reads the written form and nothing else.
    ///
    /// # Errors
    /// [`Fault::Form`].
    pub fn read(bytes: &[u8]) -> Result<Self, Fault> {
        let mut object = Object::read(bytes, ENTRY_LIMIT).map_err(|_| Fault::Form)?;
        let entry = Self {
            seq: number(&mut object, "seq")?,
            prev: Hash::read(&text(&mut object, "prev")?).map_err(|_| Fault::Form)?,
            body: text(&mut object, "body")?,
        };
        object.finish().map_err(|_| Fault::Form)?;
        Ok(entry)
    }

    /// The hash that the next entry names.
    ///
    /// # Errors
    /// As [`Entry::write`].
    pub fn hash(&self) -> Result<Hash, Fault> {
        Ok(Hash::of(self.write()?.as_bytes()))
    }

    /// Checks that this entry is the next one after `head`.
    ///
    /// # Errors
    /// [`Fault::Missing`] after a gap, [`Fault::Twice`] for a number that is passed,
    /// [`Fault::Broken`] if it follows another entry.
    pub fn follows(&self, head: (u64, Hash)) -> Result<(), Fault> {
        let next = head.0.checked_add(1).ok_or(Fault::Form)?;
        match self.seq.cmp(&next) {
            core::cmp::Ordering::Greater => Err(Fault::Missing),
            core::cmp::Ordering::Less => Err(Fault::Twice),
            core::cmp::Ordering::Equal if self.prev != head.1 => Err(Fault::Broken),
            core::cmp::Ordering::Equal => Ok(()),
        }
    }
}

/// A store that only adds. There is no way to change or remove, also not for its owner.
pub trait Archive {
    /// Stores entry `n` of a stream. The same bytes a second time change nothing.
    ///
    /// # Errors
    /// [`Fault::Twice`] for other bytes under a used number.
    fn put(&self, stream: &str, n: u64, bytes: &[u8]) -> Result<(), Fault>;

    /// For how long, in ms, the store itself refuses everybody, its operator too, to remove
    /// or change what it has taken, or to shorten that time (SAF-025).
    ///
    /// # Errors
    /// [`Fault::Store`].
    fn keeps_ms(&self) -> Result<u64, Fault>;

    /// Entry `n` of a stream, or nothing.
    ///
    /// # Errors
    /// [`Fault::Store`].
    fn get(&self, stream: &str, n: u64) -> Result<Option<Vec<u8>>, Fault>;
}

/// An archive in a folder: for tests and for checking a copy.
pub struct Folder(pub PathBuf);

impl Folder {
    fn path(&self, stream: &str, n: u64) -> Result<PathBuf, Fault> {
        let plain = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit() || b"-_.".contains(&c);
        if stream.starts_with('.') || stream.is_empty() || !stream.bytes().all(plain) {
            return Err(Fault::Form);
        }
        Ok(self.0.join(stream).join(n.write()))
    }
}

impl Archive for Folder {
    /// A folder holds nothing against its owner.
    fn keeps_ms(&self) -> Result<u64, Fault> {
        Ok(0)
    }

    fn put(&self, stream: &str, n: u64, bytes: &[u8]) -> Result<(), Fault> {
        let path = self.path(stream, n)?;
        fs::create_dir_all(self.0.join(stream)).map_err(|_| Fault::Store)?;
        // Written aside and linked into place: a stop in between leaves no half entry, and a
        // link never replaces what is there.
        let aside = path.with_extension("new");
        let mut file = fs::File::create(&aside).map_err(|_| Fault::Store)?;
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| Fault::Store)?;
        let linked = fs::hard_link(&aside, &path);
        fs::remove_file(&aside).map_err(|_| Fault::Store)?;
        match linked {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => match self.get(stream, n)? {
                Some(there) if there == bytes => Ok(()),
                _ => Err(Fault::Twice),
            },
            Err(_) => Err(Fault::Store),
        }
    }

    fn get(&self, stream: &str, n: u64) -> Result<Option<Vec<u8>>, Fault> {
        match fs::read(self.path(stream, n)?) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(_) => Err(Fault::Store),
        }
    }
}
