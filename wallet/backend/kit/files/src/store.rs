// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Put, get and delete, with their limits.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures_util::StreamExt as _;
use kit_ids::Random;
use object_store::path::Path;
use object_store::{Error, ObjectStore, ObjectStoreExt as _, PutMode, PutOptions};
use tokio::sync::Semaphore;
use tokio::time::timeout;

use crate::SealingKeys;
use crate::keys::OVERHEAD;

/// Random bytes of a reference; in the store they are written as hex digits.
const REFERENCE: usize = 16;

/// Whose files these are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    /// The module.
    pub module: &'static str,
    /// The kind of file.
    pub kind: &'static str,
}

/// The name of a file, made by the store.
#[derive(Clone, PartialEq, Eq)]
pub struct Reference(String);

impl Reference {
    /// A reference from outside, if it has the exact form of one.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let digit = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        let right = text.len() == REFERENCE * 2 && text.bytes().all(digit);
        right.then(|| Self(text.to_owned()))
    }

    /// For the record of the module that holds the file.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn fresh(random: &dyn Random) -> Self {
        let mut bytes = [0_u8; REFERENCE];
        random.fill(&mut bytes);
        let digits = bytes.iter().map(|byte| format!("{byte:02x}"));
        Self(digits.collect())
    }
}

impl fmt::Debug for Reference {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Reference(..)")
    }
}

/// Why a call gave nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Fault {
    /// No file of this area, reference and owner can be read: there is none, or what lies
    /// there is foreign, changed, cut or too large.
    #[error("no such file")]
    NotFound,
    /// The store has not answered. The call may or may not have taken effect.
    #[error("the store does not answer")]
    Unavailable,
}

/// The bounds of the calls.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// For one call with its repeats and its wait for a turn.
    pub deadline: Duration,
    /// Repeats of a request.
    pub retries: usize,
    /// Calls at once.
    pub at_once: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            deadline: Duration::from_secs(10),
            retries: 2,
            at_once: 8,
        }
    }
}

/// The files of one cell.
pub struct Files {
    store: Arc<dyn ObjectStore>,
    cell: String,
    keys: SealingKeys,
    random: Arc<dyn Random>,
    deadline: Duration,
    turns: Semaphore,
    refused: AtomicU64,
}

impl fmt::Debug for Files {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Files(..)")
    }
}

/// The additional data: every part with its length, so that no two run into each other.
fn binding(cell: &str, area: Area, reference: &Reference, bound: &[u8]) -> Vec<u8> {
    let mut out = b"wallet.file.1".to_vec();
    let parts = [
        cell.as_bytes(),
        area.module.as_bytes(),
        area.kind.as_bytes(),
        reference.0.as_bytes(),
        bound,
    ];
    for part in parts {
        let length = u64::try_from(part.len()).unwrap_or(u64::MAX);
        out.extend_from_slice(&length.to_be_bytes());
        out.extend_from_slice(part);
    }
    out
}

/// The name of the object: the area and the reference, nothing of a person.
fn place(area: Area, reference: &Reference) -> Path {
    Path::from_iter([area.module, area.kind, &reference.0])
}

/// Whether the whole bucket is missing. Then nothing is known of the file: it is neither absent
/// nor deleted, and a wrong setting must not read as a deletion.
fn no_bucket(source: &(dyn std::error::Error + Send + Sync)) -> bool {
    format!("{source:?}").contains("NoSuchBucket")
}

impl Files {
    /// The files of `cell` in `store`.
    #[must_use]
    pub fn new(
        store: Arc<dyn ObjectStore>,
        cell: impl Into<String>,
        keys: SealingKeys,
        random: Arc<dyn Random>,
        limits: Limits,
    ) -> Self {
        Self {
            store,
            cell: cell.into(),
            keys,
            random,
            deadline: limits.deadline,
            turns: Semaphore::new(limits.at_once),
            refused: AtomicU64::new(0),
        }
    }

    /// How often a file that could not be read was asked for. It tells nothing of which.
    #[must_use]
    pub fn refused(&self) -> u64 {
        self.refused.load(Ordering::Relaxed)
    }

    async fn turn<T>(&self, work: impl Future<Output = Result<T, Fault>>) -> Result<T, Fault> {
        let work = async {
            let turn = self.turns.acquire().await;
            let _turn = turn.map_err(|_| Fault::Unavailable)?;
            work.await
        };
        match timeout(self.deadline, work).await {
            Ok(done) => done,
            Err(_) => Err(Fault::Unavailable),
        }
    }

    /// A new reference. A caller writes it down before [`Files::put_as`], so that a file whose
    /// storing it did not see through can still be deleted.
    #[must_use]
    pub fn reference(&self) -> Reference {
        Reference::fresh(self.random.as_ref())
    }

    /// Stores a file under a reference of [`Files::reference`]. After an error the caller
    /// deletes what its own record names and nothing confirmed: it is not done here, because a
    /// repeat would then delete the file that the first call has stored.
    ///
    /// # Errors
    /// The store does not answer, or holds a file under this reference.
    pub async fn put_as(
        &self,
        area: Area,
        reference: &Reference,
        bound: &[u8],
        content: &[u8],
    ) -> Result<(), Fault> {
        self.write(area, reference, bound, content).await
    }

    /// Seals the content and stores it. `bound` is what the module names as its owner.
    ///
    /// # Errors
    /// `Unavailable`.
    pub async fn put(&self, area: Area, bound: &[u8], content: &[u8]) -> Result<Reference, Fault> {
        let reference = self.reference();
        let written = self.write(area, &reference, bound, content).await;
        if written.is_err() {
            // The answer may be lost and the file stored: nobody would know of it, and nothing
            // would ever delete it. The reference is fresh, so no other file is meant.
            let _gone = self.delete(area, &reference).await;
        }
        written.map(|()| reference)
    }

    /// Writes only where nothing is.
    async fn write(
        &self,
        area: Area,
        reference: &Reference,
        bound: &[u8],
        content: &[u8],
    ) -> Result<(), Fault> {
        let binding = binding(&self.cell, area, reference, bound);
        let sealed = self.keys.seal(self.random.as_ref(), &binding, content);
        let sealed = sealed.ok_or(Fault::Unavailable)?;
        let options = PutOptions {
            mode: PutMode::Create,
            ..PutOptions::default()
        };
        let place = place(area, reference);
        self.turn(async {
            let put = self.store.put_opts(&place, sealed.into(), options).await;
            put.map(|_| ()).map_err(|_| Fault::Unavailable)
        })
        .await
    }

    /// The content of the file, at most `most` bytes of it.
    ///
    /// # Errors
    /// `NotFound` or `Unavailable`.
    pub async fn get(
        &self,
        area: Area,
        reference: &Reference,
        bound: &[u8],
        most: usize,
    ) -> Result<Vec<u8>, Fault> {
        let place = place(area, reference);
        let most = most.saturating_add(OVERHEAD);
        let read = self.turn(async {
            let found = self.store.get(&place).await.map_err(|fault| match fault {
                Error::NotFound { source, .. } if !no_bucket(&*source) => Fault::NotFound,
                _ => Fault::Unavailable,
            })?;
            // The stated length is not believed: the bytes are counted as they come.
            let mut parts = found.into_stream();
            let mut sealed = Vec::new();
            while let Some(part) = parts.next().await {
                let part = part.map_err(|_| Fault::Unavailable)?;
                if part.len() > most.saturating_sub(sealed.len()) {
                    return Err(Fault::NotFound);
                }
                sealed.extend_from_slice(&part);
            }
            Ok(sealed)
        });
        let binding = binding(&self.cell, area, reference, bound);
        let content = read.await.and_then(|sealed| {
            let open = self.keys.open(&binding, &sealed);
            open.ok_or(Fault::NotFound)
        });
        if content == Err(Fault::NotFound) {
            self.refused.fetch_add(1, Ordering::Relaxed);
        }
        content
    }

    /// Deletes the file; done as well when it was gone already.
    ///
    /// # Errors
    /// `Unavailable`.
    pub async fn delete(&self, area: Area, reference: &Reference) -> Result<(), Fault> {
        let place = place(area, reference);
        self.turn(async {
            match self.store.delete(&place).await {
                Err(Error::NotFound { source, .. }) if !no_bucket(&*source) => Ok(()),
                done => done.map_err(|_| Fault::Unavailable),
            }
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use object_store::memory::InMemory;

    use super::*;

    const AREA: Area = Area {
        module: "sample",
        kind: "paper",
    };

    #[tokio::test]
    async fn a_second_write_at_a_name_changes_nothing() {
        let keys = SealingKeys::parse(&format!("1 {}", "0a".repeat(32))).unwrap();
        let random = Arc::new(kit_ids::SystemRandom);
        let store = Arc::new(InMemory::new());
        let files = Files::new(store, "c", keys, random, Limits::default());
        let reference = files.put(AREA, b"one", b"first").await.unwrap();
        let second = files.write(AREA, &reference, b"one", b"second").await;
        assert_eq!(second, Err(Fault::Unavailable));
        let read = files.get(AREA, &reference, b"one", 100).await.unwrap();
        assert_eq!(read, b"first");
    }
}
