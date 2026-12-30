// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The cover: how much money of each account is proven (SAF-002, SAF-012, SAF-013), and the
//! roots of all chains (SAF-023).

use proofs::{Balance, Cover, Covered, Currency, Hash, Instant, LedgerAccountId, Owner, Word as _};
use tokio_postgres::Transaction;
use wallet_verify::roots::{Heads, Signer, Stamp, seal};
use wallet_verify::{Archive, Fault, start};

use crate::verdict::Unseal;
use crate::{Watch, db};

/// How long a cover may be used.
const LIFE: u64 = 10_000;

/// The highest permit up to which every permit is known and its debit or hold is in the books.
const PERMITS: &str = "SELECT coalesce(max(p.n), 0) FROM watch.permit p WHERE NOT EXISTS (
    SELECT 1 FROM generate_series(1, p.n) g(n)
    LEFT JOIN watch.permit q ON q.n = g.n
    WHERE q.n IS NULL OR (NOT EXISTS (SELECT 1 FROM watch.journal j WHERE j.movement = q.movement)
        AND NOT EXISTS (SELECT 1 FROM watch.hold h WHERE h.movement = q.movement)))";

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    pub(crate) async fn now(&self) -> Result<u64, Fault> {
        let sql = "SELECT (extract(epoch FROM clock_timestamp()) * 1000)::bigint";
        let row = self.db.lock().await.query_one(sql, &[]).await.map_err(db)?;
        u64::try_from(row.get::<_, i64>(0)).map_err(|_| Fault::Form)
    }

    /// The signed cover of all accounts in batches of at most `cover_batch`, all from one state
    /// of the books and each with its own number, or nothing: no cover while the tap of any
    /// database is behind or has faulted, or while a permit is missing.
    ///
    /// # Errors
    /// [`Fault::Missing`] when a condition is not met, otherwise the fault of the store or key.
    pub async fn cover(&self) -> Result<Vec<String>, Fault> {
        let now = self.now().await?;
        let mut client = self.db.lock().await;
        let tx = client
            .build_transaction()
            .isolation_level(tokio_postgres::IsolationLevel::RepeatableRead);
        let tx = tx.start().await.map_err(db)?;
        let fresh = "SELECT count(*) > 0 AND bool_and(coalesce(h.caught_up_at > \
                     clock_timestamp() - $1::bigint * interval '1 ms', false)) \
                     FROM watch.source s LEFT JOIN watch.head h ON h.stream = 'changes.' || s.database";
        let fresh: bool = tx
            .query_one(fresh, &[&self.settings.stream_delay])
            .await
            .map_err(db)?
            .get(0);
        let permits: i64 = tx.query_one(PERMITS, &[]).await.map_err(db)?.get(0);
        let highest = "SELECT coalesce(max(n), 0) FROM watch.permit";
        let highest: i64 = tx.query_one(highest, &[]).await.map_err(db)?.get(0);
        if !fresh || permits != highest {
            return Err(Fault::Missing);
        }
        let sql = "SELECT account::text, owner, currency, available, last_seq FROM watch.account_view \
                   WHERE owner IS NOT NULL ORDER BY account";
        let mut accounts = Vec::new();
        for row in tx.query(sql, &[]).await.map_err(db)? {
            let number = |i: usize| u64::try_from(row.get::<_, i64>(i)).map_err(|_| Fault::Form);
            let id = crate::ids::account(row.get(0))?;
            accounts.push(Covered {
                account: LedgerAccountId::read(&id).map_err(|_| Fault::Form)?,
                owner: Owner::read(row.get(1)).map_err(|_| Fault::Form)?,
                currency: Currency::read(row.get(2)).map_err(|_| Fault::Form)?,
                available: Balance::new(number(3)?).map_err(|_| Fault::Form)?,
                last_line: number(4)?,
            });
        }
        let size = self.settings.cover_batch.max(1);
        let permits = u64::try_from(permits).map_err(|_| Fault::Form)?;
        let mut batches = Vec::new();
        let mut rest = accounts.into_iter().peekable();
        // One batch also without accounts: it says up to which permit the books are.
        loop {
            let accounts: Vec<Covered> = rest.by_ref().take(size).collect();
            batches.push(self.batch(&tx, permits, accounts, now).await?);
            if rest.peek().is_none() {
                break;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(batches)
    }

    async fn batch(
        &self,
        tx: &Transaction<'_>,
        permits: u64,
        accounts: Vec<Covered>,
        now: u64,
    ) -> Result<String, Fault> {
        let count = "UPDATE watch.counter SET n = n + 1 WHERE name = 'cover' RETURNING n";
        let n: i64 = tx.query_one(count, &[]).await.map_err(db)?.get(0);
        let n = u64::try_from(n).map_err(|_| Fault::Form)?;
        let body = Cover {
            n,
            permits,
            accounts,
        };
        let at = |ms| Instant::from_millis(ms).map_err(|_| Fault::Form);
        let until = now.checked_add(LIFE).ok_or(Fault::Form)?;
        let id = format!("cover-{}", n.write());
        let times = (at(now)?, at(until)?);
        self.outside
            .stamp
            .sign(&self.outside.signer, &id, times, &body)
    }

    /// Joins the heads of all chains into the next root, has the second place sign it too and
    /// stores it (SAF-023). Returns its number.
    ///
    /// # Errors
    /// The fault of the second place, the key or the archive; then no root is counted.
    pub async fn root(&self, second: (&Stamp, &impl Signer)) -> Result<u64, Fault> {
        let at = Instant::from_millis(self.now().await?).map_err(|_| Fault::Form)?;
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        let hash32 = |b: Vec<u8>| {
            <[u8; 32]>::try_from(b)
                .map(Hash::from)
                .map_err(|_| Fault::Form)
        };
        let number = |n: i64| u64::try_from(n).map_err(|_| Fault::Form);
        let mut heads = Heads::new();
        let sql = "SELECT stream, seq, hash FROM watch.head WHERE seq > 0";
        for row in tx.query(sql, &[]).await.map_err(db)? {
            heads.insert(row.get(0), (number(row.get(1))?, hash32(row.get(2))?));
        }
        let last = "SELECT n, hash FROM watch.root ORDER BY n DESC LIMIT 1";
        let (n, prev) = match tx.query_opt(last, &[]).await.map_err(db)? {
            Some(row) => (number(row.get(0))?, hash32(row.get(1))?),
            None => (0, start()),
        };
        let n = n.checked_add(1).ok_or(Fault::Form)?;
        let watch = (&self.outside.stamp, &self.outside.signer);
        let hash = seal(&self.outside.archive, watch, second, (n, prev), &heads, at)?;
        let insert = "INSERT INTO watch.root VALUES ($1, $2)";
        let stored = i64::try_from(n).map_err(|_| Fault::Form)?;
        tx.execute(insert, &[&stored, &hash.as_bytes().as_slice()])
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}
