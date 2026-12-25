// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the parts tell, the catalogue of a database, and the day (SAF-016, SAF-021, SAF-022).

use proofs::{Hash, Word as _};
use wallet_verify::roots::Signer;
use wallet_verify::{Archive, Fault};

use crate::books::Found;
use crate::verdict::Unseal;
use crate::{Mark, PartKeys, Watch, db};

/// The instance of a record as a finding names it.
macro_rules! instance {
    () => {
        "'instance:' || r.part || '/' || split_part(r.stream, '.', 3)"
    };
}

macro_rules! of_instances {
    ($($condition:tt)+) => {
        concat!("SELECT DISTINCT ", instance!(), " FROM watch.record r WHERE ", $($condition)+)
    };
}

/// Each comparison of the records: the finding and whom it concerns.
const COMPARISONS: [(&str, &str); 8] = [
    (
        "decoy_touched",
        "SELECT DISTINCT 'part:' || part FROM watch.record WHERE kind = 'decoy'",
    ),
    (
        "foreign_program",
        "SELECT DISTINCT 'part:' || part FROM watch.record r WHERE NOT EXISTS \
         (SELECT 1 FROM watch.release a WHERE a.build = r.build)",
    ),
    (
        "foreign_call",
        of_instances!(
            "r.kind = 'call' AND NOT EXISTS (SELECT 1 FROM watch.may_call m WHERE m.op = r.op AND \
             ((m.caller = r.part AND m.peer = r.peer) OR (m.caller = r.peer AND m.peer = r.part)))"
        ),
    ),
    // The other side has had the time of a mark to say the same.
    (
        "sides_differ",
        of_instances!(
            "r.kind = 'call' AND r.received_at < clock_timestamp() - interval '5 seconds' \
             AND NOT EXISTS (SELECT 1 FROM watch.record o WHERE o.kind = 'call' AND o.op = r.op \
             AND o.part = r.peer AND o.peer = r.part)"
        ),
    ),
    (
        "forbidden_ability",
        of_instances!("r.kind = 'signal' AND r.op IN ('forbidden_ability', 'ability_refused')"),
    ),
    // A key service says that a key was used, and the part named by it does not.
    (
        "foreign_signature",
        "SELECT DISTINCT 'key:' || r.op FROM watch.record r WHERE r.part = 'keys' AND r.kind = 'key' \
         AND r.received_at < clock_timestamp() - interval '5 seconds' AND NOT EXISTS \
         (SELECT 1 FROM watch.record o WHERE o.kind = 'key' AND o.op = r.op AND o.part = r.peer)",
    ),
    (
        "foreign_release",
        "SELECT DISTINCT 'release:' || peer FROM watch.record WHERE kind = 'signal' AND op = 'foreign_release'",
    ),
    // Far above the signed profile: more than the profile allows in the last minute.
    (
        "unusual_amount",
        "SELECT 'part:' || r.part || '/' || ((extract(epoch FROM clock_timestamp()) / 60)::bigint)::text \
         FROM watch.record r JOIN watch.profile p ON p.part = r.part AND p.kind = r.kind \
         WHERE r.kind IN ('read', 'key') \
         AND r.received_at > clock_timestamp() - interval '1 minute' \
         GROUP BY r.part, p.kind, p.per_minute HAVING count(*) > p.per_minute",
    ),
];

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    /// Runs the comparisons over all instances and reacts to what does not fit.
    ///
    /// # Errors
    /// [`Fault::Store`].
    pub async fn compare(&self) -> Result<(), Fault> {
        self.touched().await?;
        let mut found = Found::new();
        for (kind, sql) in COMPARISONS {
            let rows = self.db.lock().await.query(sql, &[]).await.map_err(db)?;
            found.extend(rows.iter().map(|r| (kind, r.get::<_, String>(0))));
        }
        let silent = "SELECT 'instance:' || split_part(stream, '.', 2) || '/' || split_part(stream, '.', 3) \
                      FROM watch.head WHERE stream LIKE 'records.%' \
                      AND marked_at < clock_timestamp() - $1::bigint * interval '1 ms'";
        let rows = self
            .db
            .lock()
            .await
            .query(silent, &[&self.settings.silent_part])
            .await
            .map_err(db)?;
        found.extend(rows.iter().map(|r| ("silent_part", r.get::<_, String>(0))));
        self.react(found).await
    }

    /// The signed mark of an instance: the number and hash of its last record at a time. A
    /// mark that does not fit what is stored means that records are missing or were replaced.
    ///
    /// # Errors
    /// [`Fault::Signature`] for a mark that the instance has not signed, [`Fault::Missing`] for
    /// one that is not of now, [`Fault::Twice`] for one that was used, [`Fault::Broken`] with a
    /// finding if it does not fit the chain.
    pub async fn mark(&self, mark: &Mark<'_>, keys: &impl PartKeys) -> Result<(), Fault> {
        let Mark {
            part,
            instance,
            seq,
            hash,
            at,
            signature,
        } = *mark;
        let cell = self.outside.stamp.cell.write();
        let content = format!(
            "mark {part} {instance} {} {} {} {cell}",
            seq.write(),
            hash.write(),
            at.write()
        );
        if !keys.signed(part, instance, content.as_bytes(), signature) {
            return Err(Fault::Signature);
        }
        let limit = u64::try_from(self.settings.silent_part).map_err(|_| Fault::Form)?;
        if self.now().await?.abs_diff(at) > limit {
            return Err(Fault::Missing);
        }
        let stream = format!("records.{part}.{instance}");
        let seq = i64::try_from(seq).map_err(|_| Fault::Form)?;
        let at = i64::try_from(at).map_err(|_| Fault::Form)?;
        let client = self.db.lock().await;
        let sql = "UPDATE watch.head SET heard_at = clock_timestamp(), marked_at = clock_timestamp(), mark_ms = $4 \
                   WHERE stream = $1 AND seq = $2 AND hash = $3 AND mark_ms < $4";
        let values: [&(dyn tokio_postgres::types::ToSql + Sync); 4] =
            [&stream, &seq, &hash.as_bytes().as_slice(), &at];
        if client.execute(sql, &values).await.map_err(db)? == 1 {
            return Ok(());
        }
        let used = "SELECT 1 FROM watch.head WHERE stream = $1 AND seq = $2 AND hash = $3";
        let same = client.query_opt(used, values.get(..3).ok_or(Fault::Form)?);
        if same.await.map_err(db)?.is_some() {
            return Err(Fault::Twice);
        }
        drop(client);
        self.finding("chain_broken", &stream).await?;
        Err(Fault::Broken)
    }

    /// Compares the fingerprint of a catalogue with those of the approved migrations.
    pub(crate) async fn approved(&self, database: &str, fingerprint: Hash) -> Result<(), Fault> {
        let sql = "SELECT 1 FROM watch.catalogue WHERE database = $1 AND fingerprint = $2";
        let found = self
            .db
            .lock()
            .await
            .query_opt(sql, &[&database, &fingerprint.as_bytes().as_slice()])
            .await;
        if found.map_err(db)?.is_some() {
            return Ok(());
        }
        self.react(Found::from([(
            "foreign_schema",
            format!("module:{database}"),
        )]))
        .await
    }

    /// The day: the settlement accounts as their statements give them, against the books of the
    /// watch. A difference is a finding.
    ///
    /// # Errors
    /// [`Fault::Store`].
    pub async fn day(&self, statements: &[(&str, i64)]) -> Result<bool, Fault> {
        let mut same = true;
        for (account, balance) in statements {
            let sql = "SELECT booked FROM watch.account_view WHERE account = $1::text::uuid";
            let row = self
                .db
                .lock()
                .await
                .query_opt(sql, &[account])
                .await
                .map_err(db)?;
            if row.map(|r| r.get::<_, i64>(0)) != Some(*balance) {
                same = false;
                self.finding(
                    "day_difference",
                    &format!("{}/{}", account, balance.unsigned_abs().write()),
                )
                .await?;
            }
        }
        Ok(same)
    }
}
