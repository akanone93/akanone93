// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one call that writes a record.

use kit_db::{Cause, Context, DbError, Digest, Migration, Owner, Tx};
use proofs::{Object, Value, Word as _};

use crate::field::hex;
use crate::record::part_word;
use crate::store::{AddRecord, Forget, HoldChain, OpenChain};
use crate::{Entry, Kind, Op, Record};

/// The tables of the records in every module. It comes after the migrations of the kit.
pub const RECORD_MIGRATION: Migration = Migration::new(
    7,
    "0007_records",
    include_str!("../migrations/0007_records.sql"),
);

/// The pen of one instance of a part. Each module of the instance has a chain of its own.
#[derive(Clone, Copy, Debug)]
pub struct Journal {
    part: &'static str,
    instance: [u8; 16],
    build: Digest,
}

fn refused() -> DbError {
    DbError::Unexpected {
        code: "22023".to_owned(),
    }
}

impl Journal {
    /// The journal of an instance. Its number is new at every start of the program. Nothing for
    /// a part that no module map holds.
    #[must_use]
    pub fn new(part: &str, instance: [u8; 16], build: Digest) -> Option<Self> {
        let part = part_word(part)?;
        Some(Self {
            part,
            instance,
            build,
        })
    }

    /// The program.
    #[must_use]
    pub const fn part(&self) -> &'static str {
        self.part
    }

    /// The name of the chain of this instance in a module.
    #[must_use]
    pub fn chain<M: Owner>(&self) -> String {
        format!("{}.{}", hex(&self.instance), M::MODULE.name())
    }

    /// Writes a record into the transaction of what it records, and returns its number. Make it
    /// the last statement: the chain is locked until the transaction ends. The first record of a
    /// chain is preceded by that of the start.
    ///
    /// # Errors
    /// What the database says; `NotAllowed` if too many records wait for the watch.
    pub async fn write<M: Owner>(
        &self,
        tx: &mut Tx<'_>,
        _: M,
        record: &Record,
    ) -> Result<u64, DbError> {
        if !record.sound() {
            return Err(refused());
        }
        let chain = self.chain::<M>();
        tx.run::<OpenChain<M>>((&chain, self.part)).await?;
        let head = tx.optional::<HoldChain<M>>((&chain,)).await?;
        let (seq, hash, now) = head.ok_or_else(refused)?;
        let mut at = u64::try_from(seq).map_err(|_| refused())?;
        let mut prev = proofs::Hash::from(*hash.as_bytes());
        if at == 0 && record.kind() != Kind::Start {
            let start = Record::new(Kind::Start, Op::job("program.start"));
            let entry = self.entry(tx, &chain, &start, (at, prev), now)?;
            prev = self.add::<M>(tx, &chain, start.kind(), &entry).await?;
            at = entry.seq;
        }
        let entry = self.entry(tx, &chain, record, (at, prev), now)?;
        self.add::<M>(tx, &chain, record.kind(), &entry).await?;
        Ok(entry.seq)
    }

    /// Writes a record in a transaction of its own: for what changes nothing else, such as a
    /// refusal.
    ///
    /// # Errors
    /// As [`Journal::write`].
    pub async fn write_alone<M: Owner>(
        &self,
        context: &mut Context,
        module: M,
        cause: Cause,
        records: &[Record],
    ) -> Result<(), DbError> {
        let journal = *self;
        context
            .transaction_boxed(cause, |tx| {
                Box::pin(async move {
                    for record in records {
                        journal.write(tx, module, record).await?;
                    }
                    Ok(())
                })
            })
            .await
    }

    fn entry(
        &self,
        tx: &Tx<'_>,
        chain: &str,
        record: &Record,
        head: (u64, proofs::Hash),
        now: i64,
    ) -> Result<Entry, DbError> {
        let mut body = Object::new();
        let at = u64::try_from(now).map_err(|_| refused())?;
        let mut members = vec![
            ("part", self.part.to_owned()),
            ("instance", chain.to_owned()),
            ("build", hex(self.build.as_bytes())),
            ("at", at.write()),
        ];
        if record.kind() == Kind::Change {
            members.push(("cause", hex(tx.cause().as_bytes())));
        }
        // The trace of the request, unless the record names its own.
        if !record.traced() {
            members.push(("trace", hex(tx.request().trace.as_bytes())));
        }
        for (name, value) in members {
            body.put(name, Value::Text(value)).map_err(|_| refused())?;
        }
        record.put_fields(&mut body).ok_or_else(refused)?;
        Ok(Entry {
            seq: head.0.checked_add(1).ok_or_else(refused)?,
            prev: head.1,
            body: body.write(),
        })
    }

    async fn add<M: Owner>(
        &self,
        tx: &mut Tx<'_>,
        chain: &str,
        kind: Kind,
        entry: &Entry,
    ) -> Result<proofs::Hash, DbError> {
        let seq = i64::try_from(entry.seq).map_err(|_| refused())?;
        let text = entry.write().map_err(|_| refused())?;
        tx.run::<AddRecord<M>>((chain, seq, kind.word(), &text))
            .await?;
        Ok(proofs::Hash::of(text.as_bytes()))
    }
}

/// Removes records of a chain that the watch, and for signals the monitoring, have.
///
/// # Errors
/// What the database says.
pub async fn forget_records<M: Owner>(tx: &mut Tx<'_>, _: M, chain: &str) -> Result<u64, DbError> {
    tx.run::<Forget<M>>((chain,)).await
}
