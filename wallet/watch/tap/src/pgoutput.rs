// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The form in which the decoder of the database (`pgoutput`, version 1) writes transactions.
//! What is not known is refused: the tap never skips a message that it cannot read.

use std::collections::BTreeMap;

use wallet_verify::Fault;

/// What happened to a row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A new row.
    Insert,
    /// A changed row.
    Update,
    /// A removed row.
    Delete,
    /// A table was emptied.
    Truncate,
}

impl Kind {
    /// The written form.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Insert => "insert",
            Self::Update => "update",
            Self::Delete => "delete",
            Self::Truncate => "truncate",
        }
    }
}

/// The columns of one row with a value, as `(name, text)`.
pub type Row = Vec<(String, String)>;

/// One changed row. It has no `Debug`: it may hold personal values.
pub struct Change {
    /// Schema and name of the table.
    pub table: String,
    /// What happened.
    pub kind: Kind,
    /// The row after the change.
    pub new: Row,
    /// The row or its key before the change.
    pub old: Row,
}

/// One committed transaction, in the order of the commits.
pub struct Transaction {
    /// Position of the end of the commit: the place from which reading continues.
    pub end: u64,
    /// Its changes.
    pub changes: Vec<Change>,
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, n: usize) -> Result<&'a [u8], Fault> {
        let (head, rest) = self.0.split_at_checked(n).ok_or(Fault::Form)?;
        self.0 = rest;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Fault> {
        self.bytes(N)?.try_into().map_err(|_| Fault::Form)
    }

    fn byte(&mut self) -> Result<u8, Fault> {
        Ok(u8::from_be_bytes(self.array()?))
    }

    fn short(&mut self) -> Result<u16, Fault> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    fn int(&mut self) -> Result<u32, Fault> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    fn name(&mut self) -> Result<String, Fault> {
        let end = self.0.iter().position(|b| *b == 0).ok_or(Fault::Form)?;
        let text = String::from_utf8(self.bytes(end)?.to_vec()).map_err(|_| Fault::Form)?;
        self.byte()?;
        Ok(text)
    }
}

/// A table as the stream describes it before its first change.
struct Table {
    name: String,
    columns: Vec<String>,
}

fn table(from: &mut Reader<'_>) -> Result<(u32, Table), Fault> {
    let id = from.int()?;
    let name = format!("{}.{}", from.name()?, from.name()?);
    from.byte()?;
    let mut columns = Vec::new();
    for _ in 0..from.short()? {
        from.byte()?;
        columns.push(from.name()?);
        from.bytes(8)?;
    }
    Ok((id, Table { name, columns }))
}

fn row(from: &mut Reader<'_>, table: &Table) -> Result<Row, Fault> {
    if usize::from(from.short()?) != table.columns.len() {
        return Err(Fault::Form);
    }
    let mut row = Row::new();
    for column in &table.columns {
        match from.byte()? {
            // Null, or a large value that the change did not touch.
            b'n' | b'u' => {}
            b't' => {
                let length = usize::try_from(from.int()?).map_err(|_| Fault::Form)?;
                let value = from.bytes(length)?.to_vec();
                let value = String::from_utf8(value).map_err(|_| Fault::Form)?;
                row.push((column.clone(), value));
            }
            _ => return Err(Fault::Form),
        }
    }
    Ok(row)
}

fn change(tag: u8, from: &mut Reader<'_>, tables: &BTreeMap<u32, Table>) -> Result<Change, Fault> {
    let table = tables.get(&from.int()?).ok_or(Fault::Form)?;
    let kind = match tag {
        b'I' => Kind::Insert,
        b'U' => Kind::Update,
        _ => Kind::Delete,
    };
    let (mut old, mut new) = (Row::new(), Row::new());
    while !from.0.is_empty() {
        match from.byte()? {
            b'N' => new = row(from, table)?,
            b'K' | b'O' => old = row(from, table)?,
            _ => return Err(Fault::Form),
        }
    }
    Ok(Change {
        table: table.name.clone(),
        kind,
        new,
        old,
    })
}

/// Reads the messages of one call of the decoder.
///
/// # Errors
/// [`Fault::Form`] for anything that is not read completely.
pub fn read<'a>(messages: impl IntoIterator<Item = &'a [u8]>) -> Result<Vec<Transaction>, Fault> {
    let mut tables = BTreeMap::new();
    let (mut done, mut open) = (Vec::new(), None::<Vec<Change>>);
    for message in messages {
        let mut from = Reader(message);
        match from.byte()? {
            b'B' if open.is_none() => open = Some(Vec::new()),
            b'C' => {
                from.bytes(9)?;
                let end = u64::from_be_bytes(from.array()?);
                let changes = open.take().ok_or(Fault::Form)?;
                done.push(Transaction { end, changes });
            }
            b'R' => {
                let (id, described) = table(&mut from)?;
                tables.insert(id, described);
            }
            tag @ (b'I' | b'U' | b'D') => {
                let one = change(tag, &mut from, &tables)?;
                open.as_mut().ok_or(Fault::Form)?.push(one);
            }
            b'T' => {
                let count = from.int()?;
                from.byte()?;
                for _ in 0..count {
                    let table = tables.get(&from.int()?).ok_or(Fault::Form)?.name.clone();
                    let one = Change {
                        table,
                        kind: Kind::Truncate,
                        new: Row::new(),
                        old: Row::new(),
                    };
                    open.as_mut().ok_or(Fault::Form)?.push(one);
                }
            }
            // The name of a type or an origin: it changes no row.
            b'Y' | b'O' => {}
            _ => return Err(Fault::Form),
        }
    }
    if open.is_some() {
        return Err(Fault::Form);
    }
    Ok(done)
}
