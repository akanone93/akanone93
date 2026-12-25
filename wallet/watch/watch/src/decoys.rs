// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Decoys (watch §4.9): entries that nobody uses and that look real. Which they are is known
//! here and to the release line that plants them, and leaves the watch on no way.

use wallet_verify::roots::Signer;
use wallet_verify::{Archive, Fault};

use crate::books::Found;
use crate::verdict::Unseal;
use crate::{Watch, db};

/// The release line, which puts decoys into the cell and takes them out.
pub trait Planter {
    /// Plants a decoy of this kind (`customer`, `file`, `table`, `address`, `key` or `staff`)
    /// and returns what names it in records: an ID, a table, a keyed address or a key.
    ///
    /// # Errors
    /// [`Fault::Store`] if nothing was planted.
    fn plant(&self, kind: &str) -> Result<String, Fault>;

    /// Takes a decoy out of the cell.
    ///
    /// # Errors
    /// [`Fault::Store`] if it is still there.
    fn remove(&self, kind: &str, reference: &str) -> Result<(), Fault>;
}

const KINDS: [&str; 6] = ["customer", "file", "table", "address", "key", "staff"];

/// A decoy is changed a day before it is 30 days old.
const YOUNG: &str = "SELECT count(*) FROM watch.decoy WHERE kind = $1 AND removed_at IS NULL \
    AND planted_at > clock_timestamp() - interval '29 days'";
const OLD: &str = "SELECT reference FROM watch.decoy WHERE kind = $1 AND removed_at IS NULL \
    AND planted_at <= clock_timestamp() - interval '29 days' ORDER BY planted_at";
const TOUCHED: &str = "WITH fresh AS (UPDATE watch.record SET checked = true WHERE NOT checked \
    RETURNING part, kind, op, principal, subjects, source) \
    SELECT DISTINCT f.part, f.principal FROM fresh f JOIN watch.decoy d ON d.reference = f.principal \
    OR d.reference = ANY (f.subjects) OR d.reference = f.source \
    OR (f.kind = 'key' AND d.reference = f.op)";

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    async fn wanted(&self, kind: &str) -> Result<u64, Fault> {
        if kind != "customer" {
            return Ok(self.settings.decoys_other.max(1));
        }
        let sql = "SELECT count(DISTINCT owner) FROM watch.account";
        let row = self.db.lock().await.query_one(sql, &[]).await.map_err(db)?;
        let customers = u64::try_from(row.get::<_, i64>(0)).map_err(|_| Fault::Form)?;
        let share = customers.saturating_mul(self.settings.decoys_per_million);
        Ok(share.div_ceil(1_000_000).max(20))
    }

    /// Plants what is missing and takes out what is old, so that every kind always has its
    /// number and none is 30 days old (SAF-040).
    ///
    /// # Errors
    /// The fault of the planter or store; the rest is done at the next call.
    pub async fn renew_decoys(&self, planter: &impl Planter) -> Result<(), Fault> {
        for kind in KINDS {
            let wanted = self.wanted(kind).await?;
            let row = self.db.lock().await.query_one(YOUNG, &[&kind]).await;
            let young =
                u64::try_from(row.map_err(db)?.get::<_, i64>(0)).map_err(|_| Fault::Form)?;
            for _ in young..wanted {
                let reference = planter.plant(kind)?;
                let sql = "INSERT INTO watch.decoy (kind, reference) VALUES ($1, $2)";
                let client = self.db.lock().await;
                client
                    .execute(sql, &[&kind, &reference])
                    .await
                    .map_err(db)?;
            }
            let old = self.db.lock().await.query(OLD, &[&kind]).await;
            for row in old.map_err(db)? {
                let reference: &str = row.get(0);
                planter.remove(kind, reference)?;
                let sql =
                    "UPDATE watch.decoy SET removed_at = clock_timestamp() WHERE reference = $1";
                let client = self.db.lock().await;
                client.execute(sql, &[&reference]).await.map_err(db)?;
            }
        }
        Ok(())
    }

    /// Finds the records that touched a decoy, also one that was taken out, and stops the part;
    /// a staff person is named in a finding of its own (SAF-041).
    pub(crate) async fn touched(&self) -> Result<(), Fault> {
        let mut found = Found::new();
        {
            let mut client = self.db.lock().await;
            let tx = client.transaction().await.map_err(db)?;
            for row in tx.query(TOUCHED, &[]).await.map_err(db)? {
                found.insert(("decoy_touched", format!("part:{}", row.get::<_, &str>(0))));
                let who: Option<String> = row.get(1);
                if let Some(staff) = who.filter(|w| w.starts_with("stf_")) {
                    found.insert(("decoy_touched", format!("staff:{staff}")));
                }
            }
            Self::note(&tx, &found).await?;
            tx.commit().await.map_err(db)?;
        }
        self.handle().await
    }
}
