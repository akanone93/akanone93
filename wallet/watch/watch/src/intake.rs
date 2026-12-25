// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The collector: takes chains from the tap and the parts, only as they continue, into the
//! archive first and then into the books (SAF-001, SAF-002, RCV-014).

use proofs::Hash;
use tokio_postgres::Transaction;
use wallet_tap::{Collector, Stored};
use wallet_verify::roots::Signer;
use wallet_verify::{Archive, Entry, Fault, start};

use crate::told::Record;
use crate::verdict::Unseal;
use crate::{Watch, db};

/// The head of a stream, locked until the transaction ends.
async fn head(tx: &Transaction<'_>, stream: &str) -> Result<Stored, Fault> {
    let insert =
        "INSERT INTO watch.head (stream, seq, hash) VALUES ($1, 0, $2) ON CONFLICT DO NOTHING";
    let zero = start();
    tx.execute(insert, &[&stream, &zero.as_bytes().as_slice()])
        .await
        .map_err(db)?;
    let query = "SELECT seq, hash, end_lsn FROM watch.head WHERE stream = $1 FOR UPDATE";
    let row = tx.query_one(query, &[&stream]).await.map_err(db)?;
    let hash: Vec<u8> = row.get(1);
    Ok(Stored {
        seq: u64::try_from(row.get::<_, i64>(0)).map_err(|_| Fault::Form)?,
        hash: Hash::from(<[u8; 32]>::try_from(hash).map_err(|_| Fault::Form)?),
        end: u64::try_from(row.get::<_, i64>(2)).map_err(|_| Fault::Form)?,
    })
}

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    /// Checks that the entries continue the stream, archives them and moves the head.
    async fn append(
        &self,
        tx: &Transaction<'_>,
        stream: &str,
        end: u64,
        entries: &[Entry],
    ) -> Result<(), Fault> {
        // A store that would let go earlier takes nothing: the sender keeps it (SAF-025).
        if self.outside.archive.keeps_ms()? < self.settings.keep {
            return Err(Fault::Store);
        }
        let mut at = head(tx, stream).await?;
        for entry in entries {
            entry.follows((at.seq, at.hash))?;
            self.outside
                .archive
                .put(stream, entry.seq, entry.write()?.as_bytes())?;
            (at.seq, at.hash) = (entry.seq, entry.hash()?);
        }
        let update = "UPDATE watch.head SET seq = $2, hash = $3, end_lsn = greatest(end_lsn, $4), \
                      heard_at = clock_timestamp() WHERE stream = $1";
        let seq = i64::try_from(at.seq).map_err(|_| Fault::Form)?;
        let end = i64::try_from(end).map_err(|_| Fault::Form)?;
        let hash = at.hash.as_bytes().as_slice();
        tx.execute(update, &[&stream, &seq, &hash, &end])
            .await
            .map_err(db)?;
        Ok(())
    }

    /// The last record of an instance that is stored, from which a part that was cut off from
    /// the watch goes on (SAF-004).
    ///
    /// # Errors
    /// [`Fault::Store`].
    pub async fn record_head(&self, part: &str, instance: &str) -> Result<(u64, Hash), Fault> {
        let stream = format!("records.{part}.{instance}");
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        let stored = head(&tx, &stream).await?;
        tx.rollback().await.map_err(db)?;
        Ok((stored.seq, stored.hash))
    }

    /// Takes records of one instance of a part (SAF-001, SAF-004).
    ///
    /// # Errors
    /// The fault of the chain; then a finding `chain_broken` stands and nothing is stored.
    pub async fn records(
        &self,
        part: &str,
        instance: &str,
        entries: &[Entry],
    ) -> Result<(), Fault> {
        let stream = format!("records.{part}.{instance}");
        let result = self.store_records(part, &stream, entries).await;
        if matches!(
            result,
            Err(Fault::Missing | Fault::Twice | Fault::Broken | Fault::Form)
        ) {
            self.finding("chain_broken", &stream).await?;
        }
        result
    }

    async fn store_records(
        &self,
        part: &str,
        stream: &str,
        entries: &[Entry],
    ) -> Result<(), Fault> {
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        // Read before anything is archived: the archive never lets go of a number.
        let chain = stream
            .strip_prefix("records.")
            .and_then(|s| s.strip_prefix(part));
        let chain = chain.and_then(|s| s.strip_prefix('.')).ok_or(Fault::Form)?;
        let mut all = Vec::with_capacity(entries.len());
        for entry in entries {
            let told = Record::read(&entry.body, part, chain)?;
            // A chain begins with the start of its instance and never begins again.
            if (entry.seq == 1) != (told.kind == "start") {
                return Err(Fault::Form);
            }
            all.push((i64::try_from(entry.seq).map_err(|_| Fault::Form)?, told));
        }
        self.append(&tx, stream, 0, entries).await?;
        for ((seq, told), entry) in all.iter().zip(entries) {
            Self::keep(&tx, stream, *seq, part, told).await?;
            if told.kind == "signal" {
                let queue = "INSERT INTO watch.signal_out (stream, seq, entry) VALUES ($1, $2, $3)";
                let text = entry.write()?;
                tx.execute(queue, &[&stream, seq, &text])
                    .await
                    .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)
    }

    async fn keep(
        tx: &Transaction<'_>,
        stream: &str,
        seq: i64,
        part: &str,
        r: &Record,
    ) -> Result<(), Fault> {
        let insert = "INSERT INTO watch.record (stream, seq, part, kind, op, peer, build, at_ms, \
            instance, module, principal, subjects, number, purpose, result, size, cause, trace, \
            source) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, \
            $16, $17, $18, $19)";
        let values: [&(dyn tokio_postgres::types::ToSql + Sync); 19] = [
            &stream,
            &seq,
            &part,
            &r.kind,
            &r.op,
            &r.peer,
            &r.build,
            &r.at,
            &r.instance,
            &r.module,
            &r.principal,
            &r.subjects,
            &r.number,
            &r.purpose,
            &r.result,
            &r.size,
            &r.cause,
            &r.trace,
            &r.source,
        ];
        tx.execute(insert, &values).await.map_err(db).map(drop)
    }

    async fn store_changes(
        &self,
        database: &str,
        end: u64,
        entries: &[Entry],
    ) -> Result<(), Fault> {
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        self.append(&tx, &format!("changes.{database}"), end, entries)
            .await?;
        let told: Result<Vec<_>, _> = entries
            .iter()
            .map(|e| wallet_tap::told(database, &e.body))
            .collect();
        let found = self.apply(&tx, &told?).await?;
        Self::note(&tx, &found).await?;
        tx.commit().await.map_err(db)?;
        drop(client);
        self.react(found).await
    }
}

impl<A: Archive, S: Signer, U: Unseal> Collector for Watch<A, S, U> {
    async fn stored(&self, database: &str) -> Result<Stored, Fault> {
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        let stored = head(&tx, &format!("changes.{database}")).await?;
        tx.commit().await.map_err(db)?;
        Ok(stored)
    }

    async fn take(&self, database: &str, end: u64, entries: &[Entry]) -> Result<(), Fault> {
        let result = self.store_changes(database, end, entries).await;
        if matches!(
            result,
            Err(Fault::Missing | Fault::Twice | Fault::Broken | Fault::Form)
        ) {
            self.finding("chain_broken", &format!("changes.{database}"))
                .await?;
        }
        result
    }

    async fn caught_up(&self, database: &str) -> Result<(), Fault> {
        let update = "UPDATE watch.head SET caught_up_at = clock_timestamp() WHERE stream = $1";
        let stream = format!("changes.{database}");
        self.db
            .lock()
            .await
            .execute(update, &[&stream])
            .await
            .map(drop)
            .map_err(db)
    }

    async fn faulted(&self, database: &str, fault: Fault) -> Result<(), Fault> {
        let stream = format!("changes.{database}");
        // At once, not only when `watch.streamDelay` has passed: the books miss what failed.
        let update = "UPDATE watch.head SET caught_up_at = NULL WHERE stream = $1";
        self.db
            .lock()
            .await
            .execute(update, &[&stream])
            .await
            .map_err(db)?;
        // A store that does not answer is tried again; everything else is a finding.
        if fault == Fault::Store {
            return Ok(());
        }
        self.finding("chain_broken", &stream).await
    }

    async fn catalogue(&self, database: &str, fingerprint: Hash) -> Result<(), Fault> {
        self.approved(database, fingerprint).await
    }
}
