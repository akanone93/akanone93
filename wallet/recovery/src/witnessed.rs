// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The archive read back: first every root up to the one that the second place names, then the
//! streams of the databases, entry by entry. A gap, a second entry, another order or a changed
//! byte ends the reading (RCV-004, RCV-005).

use std::collections::{BTreeMap, BTreeSet};

use proofs::{Hash, Object, Value, Word as _};
use wallet_verify::roots::{Public, verify};
use wallet_verify::{Archive, ENTRY_LIMIT, Entry, Fault as Unfit, number, start, text};

use crate::Fault;

const ROOTS: &str = "roots";

/// One changed row of the old cell.
pub struct Change {
    /// Schema and name of the table.
    pub table: String,
    /// A new row, not a change of one.
    pub insert: bool,
    /// The row after the change, by column name.
    pub row: BTreeMap<String, String>,
}

/// What the archive holds, checked against the roots.
pub struct Witnessed {
    /// The number of the last root.
    pub root: u64,
    /// The hash of that root's statement.
    pub root_hash: Hash,
    /// The changes, database by database, each in the order of its stream.
    pub changes: Vec<Change>,
    /// The hashes of the entries under the root. What followed it was read, but nothing has
    /// compared it.
    pub covered: BTreeSet<[u8; 32]>,
}

/// The archive with the last root as it was read once, so that what is checked is what is used.
struct Pinned<'a, A>(&'a A, u64, Vec<u8>);

impl<A: Archive> Archive for Pinned<'_, A> {
    fn put(&self, _: &str, _: u64, _: &[u8]) -> Result<(), Unfit> {
        Err(Unfit::Store)
    }
    fn keeps_ms(&self) -> Result<u64, Unfit> {
        self.0.keeps_ms()
    }
    fn get(&self, stream: &str, n: u64) -> Result<Option<Vec<u8>>, Unfit> {
        if stream == ROOTS && n == self.1 {
            return Ok(Some(self.2.clone()));
        }
        self.0.get(stream, n)
    }
}

/// The number of entries and the last hash of each chain under a root.
type Heads<'a> = BTreeMap<&'a str, (u64, Hash)>;

/// The statement of a stored root and the heads under it.
fn parts(bytes: &[u8]) -> Result<(Hash, Heads<'_>), Fault> {
    let all = core::str::from_utf8(bytes).map_err(|_| Fault::Form)?;
    let mut lines = all.split('\n').skip(1);
    let statement = lines.next().ok_or(Fault::Form)?;
    let mut heads = BTreeMap::new();
    for line in lines.skip(1) {
        let mut words = line.split(' ');
        let mut word = || words.next().ok_or(Fault::Form);
        let name = word()?;
        let count = u64::read(word()?).map_err(|_| Fault::Form)?;
        let head = Hash::read(word()?).map_err(|_| Fault::Form)?;
        heads.insert(name, (count, head));
    }
    Ok((Hash::of(statement.as_bytes()), heads))
}

/// The hash of the statement of root `n`.
///
/// # Errors
/// [`Fault::Archive`] if it is not there.
pub fn root_hash(archive: &impl Archive, n: u64) -> Result<Hash, Fault> {
    let bytes = archive.get(ROOTS, n)?.ok_or(Unfit::Missing)?;
    Ok(parts(&bytes)?.0)
}

fn columns(value: Option<Value>) -> Result<BTreeMap<String, String>, Fault> {
    let Some(value) = value else {
        return Ok(BTreeMap::new());
    };
    let Value::List(columns) = value else {
        return Err(Fault::Form);
    };
    let split = |column: &String| {
        let (name, value) = column.split_once('=').ok_or(Fault::Form)?;
        Ok((name.to_owned(), value.to_owned()))
    };
    columns.iter().map(split).collect()
}

/// A change in the form in which the tap writes it; none for a removed row or table, because
/// nothing is removed from a rebuild.
fn change(database: &str, body: &str) -> Result<Option<Change>, Fault> {
    let mut object = Object::read(body.as_bytes(), ENTRY_LIMIT).map_err(|_| Fault::Form)?;
    if text(&mut object, "database")? != database {
        return Err(Fault::Form);
    }
    for name in ["end", "rows", "ord"] {
        number(&mut object, name)?;
    }
    let table = text(&mut object, "table")?;
    let kind = text(&mut object, "kind")?;
    let row = columns(object.take("new"))?;
    drop(object.take("old"));
    object.finish().map_err(|_| Fault::Form)?;
    Ok(
        matches!(kind.as_str(), "insert" | "update").then(|| Change {
            table,
            insert: kind == "insert",
            row,
        }),
    )
}

/// The stream of a database: all up to the witnessed head, then what follows it without a gap.
fn stream(
    archive: &impl Archive,
    database: &str,
    (count, head): (u64, Hash),
    (changes, covered): (&mut Vec<Change>, &mut BTreeSet<[u8; 32]>),
) -> Result<(), Fault> {
    let mut at = (0_u64, start());
    loop {
        let n = at.0.checked_add(1).ok_or(Fault::Form)?;
        let Some(bytes) = archive.get(database, n)? else {
            return if at.0 < count {
                Err(Unfit::Missing.into())
            } else {
                Ok(())
            };
        };
        let entry = Entry::read(&bytes)?;
        entry.follows(at)?;
        at = (n, entry.hash()?);
        if n == count && at.1 != head {
            return Err(Unfit::Broken.into());
        }
        if n <= count {
            covered.insert(*Hash::of(&bytes).as_bytes());
        }
        changes.extend(change(database, &entry.body)?);
    }
}

/// Checks all roots up to `last`, the number that the second place names, and reads the streams
/// of these databases.
///
/// # Errors
/// [`Fault::Archive`] with the first thing that does not fit: an older copy of the archive lacks
/// the last root, and the roots of another cell are not signed for this one.
pub fn read(
    archive: &impl Archive,
    public: &Public,
    last: u64,
    databases: &[String],
) -> Result<Witnessed, Fault> {
    let bytes = archive.get(ROOTS, last)?.ok_or(Unfit::Missing)?;
    let pinned = Pinned(archive, last, bytes);
    verify(&pinned, public, last).map_err(|unfit| Fault::Archive(unfit.fault))?;
    let (root_hash, heads) = parts(&pinned.2)?;
    let (mut changes, mut covered) = (Vec::new(), BTreeSet::new());
    for database in databases {
        let head = heads.get(database.as_str()).ok_or(Unfit::Missing)?;
        stream(archive, database, *head, (&mut changes, &mut covered))?;
    }
    Ok(Witnessed {
        root: last,
        root_hash,
        changes,
        covered,
    })
}
