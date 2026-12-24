// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The verdict on a movement (SAF-010, SAF-014, proofs §13). What has no definition here, or
//! no proof that this build can check, is never proven.

use proofs::Hash;
use tokio_postgres::Transaction;
use wallet_verify::roots::Signer;
use wallet_verify::{Archive, Fault};

use crate::books::Found;
use crate::{Watch, db};

/// Opens a proof that was sealed to the proof key of the watch. The key stays in its
/// partition; what is opened lives only in memory (SAF-019).
pub trait Unseal {
    /// The content of the sealed bytes.
    ///
    /// # Errors
    /// [`Fault::Signature`] if they were not sealed to this key.
    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, Fault>;
}

/// A movement as the books of the watch have it.
pub(crate) struct Movement {
    pub(crate) kind: String,
    pub(crate) party: String,
    pub(crate) source: String,
    pub(crate) destination: String,
    pub(crate) destination_party: String,
    pub(crate) currency: String,
    pub(crate) amount: u64,
    pub(crate) total: u64,
    pub(crate) created_ms: u64,
    /// When the watch first saw it.
    pub(crate) arrived_ms: u64,
}

const LOAD: &str = "SELECT type, party, source::text, destination::text, destination_party, currency, \
                    amount, total, created_ms, (extract(epoch FROM arrived_at) * 1000)::bigint \
                    FROM watch.movement WHERE id = $1::text::uuid";

pub(crate) async fn load(tx: &Transaction<'_>, id: &str) -> Result<Option<Movement>, Fault> {
    let Some(row) = tx.query_opt(LOAD, &[&id]).await.map_err(db)? else {
        return Ok(None);
    };
    let number = |i: usize| u64::try_from(row.get::<_, i64>(i)).map_err(|_| Fault::Form);
    Ok(Some(Movement {
        kind: row.get(0),
        party: row.get(1),
        source: row.get(2),
        destination: row.get(3),
        destination_party: row.get(4),
        currency: row.get(5),
        amount: number(6)?,
        total: number(7)?,
        created_ms: number(8)?,
        arrived_ms: number(9)?,
    }))
}

pub(crate) async fn booked(tx: &Transaction<'_>, id: &str) -> Result<bool, Fault> {
    let sql = "SELECT 1 FROM watch.journal WHERE movement = $1::text::uuid LIMIT 1";
    Ok(tx.query_opt(sql, &[&id]).await.map_err(db)?.is_some())
}

/// Do the lines equal those that the type gives for these amounts, on accounts of these owners
/// (checks 4 and 5)? Charges go only to accounts that belong to nobody.
pub(crate) async fn fit(tx: &Transaction<'_>, id: &str, m: &Movement) -> Result<bool, Fault> {
    let inbound = m.kind == "bank_transfer_in";
    // Inbound money comes out of one account of the institution, which belongs to nobody.
    let sql = "WITH l AS (SELECT l.account::text AS account, l.side, l.amount, l.currency, a.owner \
                 FROM watch.line l JOIN watch.journal j ON j.id = l.journal \
                 LEFT JOIN watch.account a ON a.id = l.account WHERE j.movement = $1::text::uuid) \
               SELECT coalesce(bool_and(l.currency = $2 AND ( \
                        (l.side = 'debit' AND l.amount = $3 AND CASE WHEN $4 THEN l.owner IS NULL \
                             ELSE l.account = $5 AND l.owner = $6 END) \
                     OR (l.side = 'credit' AND l.account = $7 AND l.amount = $8 AND l.owner = $9) \
                     OR (l.side = 'credit' AND l.account <> $7 AND l.owner IS NULL))), false) \
                  AND count(*) FILTER (WHERE l.side = 'debit') = 1 \
                  AND count(*) FILTER (WHERE l.side = 'credit' AND l.account = $7) = 1 \
                  AND coalesce(sum(l.amount) FILTER (WHERE l.side = 'credit'), 0) = $3 \
               FROM l";
    let total = i64::try_from(m.total).map_err(|_| Fault::Form)?;
    let amount = i64::try_from(m.amount).map_err(|_| Fault::Form)?;
    let values: [&(dyn tokio_postgres::types::ToSql + Sync); 9] = [
        &id,
        &m.currency,
        &total,
        &inbound,
        &m.source,
        &m.party,
        &m.destination,
        &amount,
        &m.destination_party,
    ];
    Ok(tx.query_one(sql, &values).await.map_err(db)?.get(0))
}

/// Whether `name` is one by which the destination is known.
pub(crate) async fn names(tx: &Transaction<'_>, m: &Movement, name: &str) -> Result<bool, Fault> {
    let sql = "SELECT 1 FROM watch.account_name WHERE hash = $1 AND account = $2::text::uuid";
    let hash = Hash::of(name.as_bytes());
    let found = tx
        .query_opt(sql, &[&hash.as_bytes().as_slice(), &m.destination])
        .await;
    Ok(found.map_err(db)?.is_some())
}

/// The reference is entered for this movement, or it already stands for this one (check 3).
pub(crate) async fn once(tx: &Transaction<'_>, reference: &str, id: &str) -> Result<bool, Fault> {
    let insert =
        "INSERT INTO watch.used_reference VALUES ($1, $2::text::uuid) ON CONFLICT DO NOTHING";
    tx.execute(insert, &[&reference, &id]).await.map_err(db)?;
    let same =
        "SELECT 1 FROM watch.used_reference WHERE reference = $1 AND movement = $2::text::uuid";
    Ok(tx
        .query_opt(same, &[&reference, &id])
        .await
        .map_err(db)?
        .is_some())
}

/// An outside payment: the payer is debited the total, and every credit goes to an account of
/// nobody, the amount to the clearing account that the movement names.
async fn fit_exit(tx: &Transaction<'_>, id: &str, m: &Movement) -> Result<bool, Fault> {
    let sql = "WITH l AS (SELECT l.account::text AS account, l.side, l.amount, l.currency, a.owner \
                 FROM watch.line l JOIN watch.journal j ON j.id = l.journal \
                 LEFT JOIN watch.account a ON a.id = l.account WHERE j.movement = $1::text::uuid) \
               SELECT coalesce(bool_and(l.currency = $2 AND ( \
                        (l.side = 'debit' AND l.amount = $3 AND l.account = $4 AND l.owner = $5) \
                     OR (l.side = 'credit' AND l.owner IS NULL \
                             AND (l.account <> $6 OR l.amount = $7)))), false) \
                  AND count(*) FILTER (WHERE l.side = 'debit') = 1 \
                  AND count(*) FILTER (WHERE l.side = 'credit' AND l.account = $6) = 1 \
                  AND coalesce(sum(l.amount) FILTER (WHERE l.side = 'credit'), 0) = $3 \
               FROM l";
    let total = i64::try_from(m.total).map_err(|_| Fault::Form)?;
    let amount = i64::try_from(m.amount).map_err(|_| Fault::Form)?;
    let values: [&(dyn tokio_postgres::types::ToSql + Sync); 7] = [
        &id,
        &m.currency,
        &total,
        &m.source,
        &m.party,
        &m.destination,
        &amount,
    ];
    Ok(tx.query_one(sql, &values).await.map_err(db)?.get(0))
}

/// The types that leave the institution and have a definition here.
pub(crate) const EXITS: [&str; 3] = ["bank_transfer_out", "account_transfer", "instant_out"];

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    async fn rule(
        &self,
        tx: &Transaction<'_>,
        id: &str,
        m: &Movement,
    ) -> Result<&'static str, Fault> {
        Ok(match m.kind.as_str() {
            "p2p_transfer" | "own_transfer" | "bank_transfer_in" if !fit(tx, id, m).await? => {
                "false"
            }
            "p2p_transfer" | "own_transfer" => self.by_person(tx, id, m, None).await?,
            // Proven by the statement of the connector, which comes on its own way.
            "bank_transfer_in" => "waiting",
            "reversal" => self.reversal(tx, id, m).await?,
            kind if EXITS.contains(&kind) => {
                if fit_exit(tx, id, m).await? {
                    self.exit(tx, id, m).await?
                } else {
                    "false"
                }
            }
            _ => "unproven",
        })
    }

    /// Judges one movement again. `waiting`: its proof is not here yet.
    pub(crate) async fn judge(
        &self,
        tx: &Transaction<'_>,
        id: &str,
        found: &mut Found,
    ) -> Result<(), Fault> {
        let Some(m) = load(tx, id).await? else {
            found.insert(("journal_without_movement", "module:ledger".into()));
            return Ok(());
        };
        // A proof may come before its journal: there is nothing to judge yet.
        if !booked(tx, id).await? {
            return Ok(());
        }
        let verdict = self.rule(tx, id, &m).await?;
        let update = "UPDATE watch.movement SET verdict = $2 WHERE id = $1::text::uuid \
                      AND verdict <> $2 AND NOT ($2 = 'waiting') AND verdict <> 'false' \
                      AND (verdict <> 'proven' OR $2 = 'false')";
        tx.execute(update, &[&id, &verdict]).await.map_err(db)?;
        if verdict == "false" || verdict == "unproven" {
            let kind = if verdict == "false" {
                "false_movement"
            } else {
                "unproven_movement"
            };
            stop_accounts(tx, id, kind, found).await?;
        }
        Ok(())
    }

    /// Inbound money that no bank or network has confirmed, and that arrived before `before_ms`,
    /// the start of the business day after its own, is a finding (watch §4.3).
    ///
    /// # Errors
    /// [`Fault::Store`].
    pub async fn overdue_inbound(&self, before_ms: u64) -> Result<(), Fault> {
        let sql = "SELECT 'connector:' || connector || '/' || id::text FROM watch.movement \
                   WHERE connector IS NOT NULL AND NOT confirmed \
                   AND arrived_at < to_timestamp($1::bigint / 1000.0)";
        let before = i64::try_from(before_ms).map_err(|_| Fault::Form)?;
        let rows = self.db.lock().await.query(sql, &[&before]).await;
        let found = rows.map_err(db)?;
        let found = found.iter().map(|r| ("inbound_unconfirmed", r.get(0)));
        self.react(found.collect()).await
    }

    /// What has waited longer than a proof may take is unproven (SAF-014).
    ///
    /// # Errors
    /// [`Fault::Store`].
    pub async fn overdue_proofs(&self) -> Result<(), Fault> {
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        let sql = "UPDATE watch.movement SET verdict = 'unproven' WHERE verdict = 'waiting' \
                   AND arrived_at < clock_timestamp() - $1 * interval '1 ms' RETURNING id::text";
        let rows = tx
            .query(
                &sql.replace("$1", "$1::bigint"),
                &[&self.settings.proof_wait],
            )
            .await
            .map_err(db)?;
        let mut found = Found::new();
        for row in rows {
            let id: &str = row.get(0);
            // A completed movement whose proof was never handed over is a finding of its own.
            let none = "SELECT 1 FROM watch.journal j WHERE j.movement = $1::text::uuid AND NOT EXISTS \
                        (SELECT 1 FROM watch.proof p WHERE p.movement = j.movement) LIMIT 1";
            if tx.query_opt(none, &[&id]).await.map_err(db)?.is_some() {
                found.insert(("proof_missing", format!("movement:{id}")));
            }
            stop_accounts(&tx, id, "unproven_movement", &mut found).await?;
        }
        Self::note(&tx, &found).await?;
        tx.commit().await.map_err(db)?;
        drop(client);
        self.react(found).await
    }
}

/// Marks the accounts of a movement to be stopped.
pub(crate) async fn stop_accounts(
    tx: &Transaction<'_>,
    id: &str,
    kind: &'static str,
    found: &mut Found,
) -> Result<(), Fault> {
    // The movement itself, so that reactions can count movements and staff are called.
    found.insert((kind, format!("movement:{id}")));
    let sql = "SELECT DISTINCT l.account::text FROM watch.line l JOIN watch.journal j ON j.id = l.journal \
               JOIN watch.account a ON a.id = l.account WHERE j.movement = $1::text::uuid AND a.owner IS NOT NULL";
    for row in tx.query(sql, &[&id]).await.map_err(db)? {
        found.insert((
            kind,
            format!("account:{}", crate::ids::account(row.get(0))?),
        ));
    }
    Ok(())
}
