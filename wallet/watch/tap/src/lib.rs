// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The tap: reads the change stream of a database and sends it to the collector of the watch.
//! It reads nothing else, writes nothing, and moves its place in the stream only after the
//! collector has stored what it sent (SAF-002, SAF-003, RCV-014).

pub mod pgoutput;

use proofs::{Hash, Object, Value, Word as _};
use tokio_postgres::Client;
use wallet_verify::{Entry, Fault, number, put, start, text};

use crate::pgoutput::{Change, Row, Transaction};

/// How far the collector has stored the stream of one database.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Stored {
    /// Number of the last entry.
    pub seq: u64,
    /// Its hash.
    pub hash: Hash,
    /// End of the last transaction that is stored completely.
    pub end: u64,
}

impl Default for Stored {
    fn default() -> Self {
        Self {
            seq: 0,
            hash: start(),
            end: 0,
        }
    }
}

/// The collector of the watch.
pub trait Collector {
    /// What is stored of a database.
    fn stored(&self, database: &str) -> impl Future<Output = Result<Stored, Fault>>;

    /// Stores one whole transaction, or nothing of it. `Ok` means that it is in the archive.
    fn take(
        &self,
        database: &str,
        end: u64,
        entries: &[Entry],
    ) -> impl Future<Output = Result<(), Fault>>;

    /// The tap has sent everything that was committed. The collector notes its own time: a
    /// stopped or slow tap stays silent here, and then no cover is given (SAF-002).
    fn caught_up(&self, database: &str) -> impl Future<Output = Result<(), Fault>>;

    /// The stream of this database stopped with a fault. The collector gives no cover from now
    /// on and names what it found; the streams of other databases go on (SAF-002).
    fn faulted(&self, database: &str, fault: Fault) -> impl Future<Output = Result<(), Fault>>;

    /// Takes the fingerprint of tables, functions, roles and rights (SAF-021).
    fn catalogue(
        &self,
        database: &str,
        fingerprint: Hash,
    ) -> impl Future<Output = Result<(), Fault>>;
}

/// The body of one change.
///
/// # Errors
/// [`Fault::Form`].
pub fn body(
    database: &str,
    end: u64,
    rows: u64,
    ord: u64,
    change: &Change,
) -> Result<String, Fault> {
    let columns = |row: &Row| Value::List(row.iter().map(|(n, v)| format!("{n}={v}")).collect());
    let mut object = Object::new();
    put(&mut object, "database", database)?;
    put(&mut object, "end", end.write())?;
    put(&mut object, "rows", rows.write())?;
    put(&mut object, "ord", ord.write())?;
    put(&mut object, "table", change.table.clone())?;
    put(&mut object, "kind", change.kind.word())?;
    for (name, row) in [("new", &change.new), ("old", &change.old)] {
        if !row.is_empty() {
            object.put(name, columns(row)).map_err(|_| Fault::Form)?;
        }
    }
    Ok(object.write())
}

/// One change as the watch reads it back.
pub struct Told {
    /// Position of its transaction.
    pub end: u64,
    /// Number of changes of the transaction.
    pub rows: u64,
    /// Its place in the transaction, from 1 on.
    pub ord: u64,
    /// Table, kind word and rows.
    pub table: String,
    /// `insert`, `update`, `delete` or `truncate`.
    pub kind: String,
    /// The row after the change.
    pub new: Row,
    /// The row before.
    pub old: Row,
}

/// Reads a body that [`body`] wrote for `database`.
///
/// # Errors
/// [`Fault::Form`].
pub fn told(database: &str, bytes: &str) -> Result<Told, Fault> {
    let mut object =
        Object::read(bytes.as_bytes(), wallet_verify::ENTRY_LIMIT).map_err(|_| Fault::Form)?;
    if text(&mut object, "database")? != database {
        return Err(Fault::Form);
    }
    let row = |value: Option<Value>| -> Result<Row, Fault> {
        match value {
            None => Ok(Row::new()),
            Some(Value::List(columns)) => columns
                .iter()
                .map(|c| {
                    c.split_once('=')
                        .map(|(n, v)| (n.into(), v.into()))
                        .ok_or(Fault::Form)
                })
                .collect(),
            Some(Value::Text(_)) => Err(Fault::Form),
        }
    };
    let told = Told {
        end: number(&mut object, "end")?,
        rows: number(&mut object, "rows")?,
        ord: number(&mut object, "ord")?,
        table: text(&mut object, "table")?,
        kind: text(&mut object, "kind")?,
        new: row(object.take("new"))?,
        old: row(object.take("old"))?,
    };
    object.finish().map_err(|_| Fault::Form)?;
    Ok(told)
}

/// Where the tap reads.
pub struct Tap<'a> {
    /// The connection of a role that has the right to replicate and no other.
    pub client: &'a Client,
    /// The database.
    pub database: &'a str,
    /// The replication slot.
    pub slot: &'a str,
    /// The publication of all tables.
    pub publication: &'a str,
}

fn lsn(position: u64) -> String {
    format!("{:X}/{:X}", position >> 32, position & 0xFFFF_FFFF)
}

impl Tap<'_> {
    async fn peek(&self, most: i32) -> Result<Vec<Transaction>, Fault> {
        let query = "SELECT data FROM pg_logical_slot_peek_binary_changes($1::text::name, NULL, $2, \
                     'proto_version', '1', 'publication_names', $3)";
        let rows = self
            .client
            .query(query, &[&self.slot, &most, &self.publication])
            .await
            .map_err(|_| Fault::Store)?;
        let messages: Vec<Vec<u8>> = rows.iter().map(|row| row.get(0)).collect();
        pgoutput::read(messages.iter().map(Vec::as_slice))
    }

    async fn advance(&self, to: u64) -> Result<(), Fault> {
        let query = "SELECT pg_replication_slot_advance($1::text::name, $2::text::pg_lsn)::text";
        let done = self.client.query(query, &[&self.slot, &lsn(to)]).await;
        done.map(drop).map_err(|_| Fault::Store)
    }

    /// Sends what has been committed, at most about `most` messages, and returns the number of
    /// transactions sent. A stop at any point loses nothing: what the collector has not stored
    /// stays in the slot, and what it has stored is not sent twice.
    ///
    /// # Errors
    /// [`Fault`] of the database, of the form or of the collector. The place does not move past
    /// anything that was not stored.
    pub async fn run(&self, collector: &impl Collector, most: i32) -> Result<usize, Fault> {
        let result = self.send(collector, most).await;
        if let Err(fault) = result {
            collector.faulted(self.database, fault).await?;
        }
        result
    }

    async fn send(&self, collector: &impl Collector, most: i32) -> Result<usize, Fault> {
        let mut stored = collector.stored(self.database).await?;
        let mut sent = 0_usize;
        // A database that stands before what was stored of it has been put back from a copy:
        // its transactions would otherwise be passed over as sent.
        let query = "SELECT (pg_current_wal_lsn() - '0/0'::pg_lsn)::bigint";
        let now = self
            .client
            .query_one(query, &[])
            .await
            .map_err(|_| Fault::Store)?;
        if u64::try_from(now.get::<_, i64>(0)).map_err(|_| Fault::Form)? < stored.end {
            return Err(Fault::Broken);
        }
        for transaction in self.peek(most).await? {
            if transaction.end > stored.end {
                let rows = u64::try_from(transaction.changes.len()).map_err(|_| Fault::Form)?;
                let mut entries = Vec::new();
                for (change, ord) in transaction.changes.iter().zip(1_u64..) {
                    let body = body(self.database, transaction.end, rows, ord, change)?;
                    let entry = Entry::after((stored.seq, stored.hash), body)?;
                    (stored.seq, stored.hash) = (entry.seq, entry.hash()?);
                    entries.push(entry);
                }
                if !entries.is_empty() {
                    collector
                        .take(self.database, transaction.end, &entries)
                        .await?;
                    stored.end = transaction.end;
                    sent = sent.saturating_add(1);
                }
            }
            self.advance(transaction.end).await?;
        }
        if self.peek(1).await?.is_empty() {
            collector.caught_up(self.database).await?;
        }
        Ok(sent)
    }

    /// Sends the fingerprint of the catalogue, which every role can read.
    ///
    /// # Errors
    /// [`Fault`] of the database or of the collector.
    pub async fn catalogue(&self, collector: &impl Collector) -> Result<(), Fault> {
        const QUERY: &str = "SELECT coalesce(string_agg(line, E'\\n' ORDER BY line COLLATE \"C\"), '') FROM (
            SELECT format('role %s %s%s%s%s%s%s', rolname, rolsuper, rolcreaterole, rolcreatedb, rolcanlogin, rolreplication, rolbypassrls) FROM pg_roles
            UNION ALL SELECT format('member %s %s %s', roleid::regrole, member::regrole, admin_option) FROM pg_auth_members
            UNION ALL SELECT format('schema %s %s %s', nspname, nspowner::regrole, nspacl) FROM pg_namespace WHERE nspname !~ '^pg_(temp|toast)'
            UNION ALL SELECT format('relation %s %s %s %s %s', c.oid::regclass, c.relkind, c.relowner::regrole, c.relacl, c.relrowsecurity) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname NOT IN ('pg_catalog', 'information_schema') AND n.nspname !~ '^pg_(temp|toast)'
            UNION ALL SELECT format('column %s %s %s %s %s', a.attrelid::regclass, a.attname, format_type(a.atttypid, a.atttypmod), a.attnotnull, a.attacl) FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid JOIN pg_namespace n ON n.oid = c.relnamespace WHERE a.attnum > 0 AND NOT a.attisdropped AND n.nspname NOT IN ('pg_catalog', 'information_schema', 'pg_toast')
            UNION ALL SELECT format('function %s %s %s %s %s', p.oid::regprocedure, p.proowner::regrole, p.proacl, p.prosecdef, md5(coalesce(p.prosrc, '') || coalesce(p.proconfig::text, ''))) FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace WHERE n.nspname NOT IN ('pg_catalog', 'information_schema')
            UNION ALL SELECT format('trigger %s %s %s', tgrelid::regclass, tgenabled, pg_get_triggerdef(oid)) FROM pg_trigger WHERE NOT tgisinternal
            UNION ALL SELECT format('constraint %s %s %s', conrelid::regclass, conname, pg_get_constraintdef(oid)) FROM pg_constraint WHERE conrelid <> 0
        ) AS all_lines(line)";
        let row = self
            .client
            .query_one(QUERY, &[])
            .await
            .map_err(|_| Fault::Store)?;
        let all: String = row.get(0);
        collector
            .catalogue(self.database, Hash::of(all.as_bytes()))
            .await
    }
}

/// Runs the taps of all databases once. A fault of one stops only its own stream.
pub async fn run_all<'a>(
    taps: &[Tap<'a>],
    collector: &impl Collector,
    most: i32,
) -> Vec<(&'a str, Result<usize, Fault>)> {
    let mut all = Vec::with_capacity(taps.len());
    for tap in taps {
        all.push((tap.database, tap.run(collector, most).await));
    }
    all
}
