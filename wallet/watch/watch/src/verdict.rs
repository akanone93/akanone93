// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The verdict on a movement (SAF-010, SAF-014, proofs §13). What has no definition here, or
//! no proof that this build can check, is never proven.

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use proofs::{
    ActCode, Connector, Content, Expected, Hash, InboundSeen, Object, RegisterEntry, RowKey,
    RowValue, Seen, SignedBytes, Statement, Tolerance, Word as _,
};
use tokio_postgres::Transaction;
use wallet_verify::roots::Signer;
use wallet_verify::{Archive, Fault, text};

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

struct Movement {
    kind: String,
    party: String,
    source: String,
    destination: String,
    destination_party: String,
    currency: String,
    amount: u64,
    total: u64,
    created_ms: u64,
}

const LOAD: &str = "SELECT type, party, source::text, destination::text, destination_party, currency, \
                    amount, total, created_ms FROM watch.movement WHERE id = $1::text::uuid";

async fn load(tx: &Transaction<'_>, id: &str) -> Result<Option<Movement>, Fault> {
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
    }))
}

async fn booked(tx: &Transaction<'_>, id: &str) -> Result<bool, Fault> {
    let sql = "SELECT 1 FROM watch.journal WHERE movement = $1::text::uuid LIMIT 1";
    Ok(tx.query_opt(sql, &[&id]).await.map_err(db)?.is_some())
}

/// Do the lines equal those that the type gives for these amounts, on accounts of these owners
/// (checks 4 and 5)? Charges go only to accounts that belong to nobody.
async fn fit(tx: &Transaction<'_>, id: &str, m: &Movement) -> Result<bool, Fault> {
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
async fn names(tx: &Transaction<'_>, m: &Movement, name: &str) -> Result<bool, Fault> {
    let sql = "SELECT 1 FROM watch.account_name WHERE hash = $1 AND account = $2::text::uuid";
    let hash = Hash::of(name.as_bytes());
    let found = tx
        .query_opt(sql, &[&hash.as_bytes().as_slice(), &m.destination])
        .await;
    Ok(found.map_err(db)?.is_some())
}

/// The reference is entered for this movement, or it already stands for this one (check 3).
async fn once(tx: &Transaction<'_>, reference: &str, id: &str) -> Result<bool, Fault> {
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

fn hex(text: &str) -> Option<Vec<u8>> {
    let pairs = text.as_bytes().chunks(2);
    pairs
        .map(|p| {
            u8::from_str_radix(core::str::from_utf8(p).ok().filter(|p| p.len() == 2)?, 16).ok()
        })
        .collect()
}

/// What a person signed, checked against the movement (checks 1 and 2).
struct Signed {
    to: String,
    reference: String,
}

/// Verifies the signature of the approval key over exactly the shown content, and that the
/// content says what the movement does. A signature of the key after a PIN needs the proof of
/// the PIN service too, which this build does not take: it is not accepted alone.
fn signed(plain: &[u8], m: &Movement, keys: &[Vec<u8>], cell: &proofs::CellId) -> Option<Signed> {
    let mut proof = Object::read(plain, 32 * 1024).ok()?;
    let content = text(&mut proof, "content").ok()?;
    let shown = text(&mut proof, "shown").ok()?;
    let key = hex(&text(&mut proof, "key").ok()?)?;
    let signature = hex(&text(&mut proof, "signature").ok()?)?;
    proof.finish().ok()?;
    let bytes = SignedBytes::new(cell, content.as_bytes(), shown.as_bytes());
    keys.contains(&key).then_some(())?;
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &key)
        .verify(bytes.as_bytes(), &signature)
        .ok()?;
    let content = Content::read(content.as_bytes()).ok()?;
    let act = match m.kind.as_str() {
        "p2p_transfer" => ActCode::PaymentSend,
        "own_transfer" => ActCode::PaymentOwn,
        _ => return None,
    };
    let money = |key, wanted: u64| match content.row(key) {
        Some(RowValue::Amount(money)) => {
            money.minor_units() == wanted && money.currency().write() == m.currency
        }
        _ => false,
    };
    let charges = m.total.checked_sub(m.amount)?;
    let fits = content.act() == act
        && content.for_party().is_none()
        && money(RowKey::Amount, m.amount)
        && money(RowKey::Total, m.total)
        && (content.row(RowKey::Charges).is_none() && charges == 0
            || money(RowKey::Charges, charges))
        && m.created_ms < content.binding().until.as_millis();
    fits.then_some(())?;
    Some(Signed {
        to: content.row(RowKey::ToAccount)?.write(),
        reference: format!("confirmation/{}", content.binding().reference.write()),
    })
}

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    async fn by_person(
        &self,
        tx: &Transaction<'_>,
        id: &str,
        m: &Movement,
    ) -> Result<&'static str, Fault> {
        let sql = "SELECT sealed FROM watch.proof WHERE movement = $1::text::uuid";
        let Some(row) = tx.query_opt(sql, &[&id]).await.map_err(db)? else {
            return Ok("waiting");
        };
        let sql = "SELECT public FROM watch.person_key WHERE party = $1";
        let keys = tx.query(sql, &[&m.party]).await.map_err(db)?;
        let keys: Vec<Vec<u8>> = keys.iter().map(|k| k.get(0)).collect();
        let plain = self.outside.unseal.open(row.get(0));
        let cell = &self.outside.stamp.cell;
        let Some(signed) = plain.ok().and_then(|p| signed(&p, m, &keys, cell)) else {
            return Ok("false");
        };
        // A destination that the watch knows as no account cannot be checked; one that names
        // another account is a lie.
        if !names(tx, m, &signed.to).await? {
            let known = "SELECT 1 FROM watch.account_name WHERE hash = $1";
            let hash = Hash::of(signed.to.as_bytes());
            let other = tx
                .query_opt(known, &[&hash.as_bytes().as_slice()])
                .await
                .map_err(db)?;
            return Ok(if other.is_some() { "false" } else { "unproven" });
        }
        let first = once(tx, &signed.reference, id).await?;
        Ok(if first { "proven" } else { "false" })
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
        let verdict = match m.kind.as_str() {
            "p2p_transfer" | "own_transfer" | "bank_transfer_in" if !fit(tx, id, &m).await? => {
                "false"
            }
            "p2p_transfer" | "own_transfer" => self.by_person(tx, id, &m).await?,
            // Proven by the statement of the connector, which comes on its own way.
            "bank_transfer_in" => "waiting",
            _ => "unproven",
        };
        let update = "UPDATE watch.movement SET verdict = $2 WHERE id = $1::text::uuid \
                      AND verdict <> $2 AND NOT ($2 = 'waiting') AND verdict <> 'false' AND (verdict <> 'proven' OR $2 = 'false')";
        tx.execute(update, &[&id, &verdict]).await.map_err(db)?;
        if verdict == "false" || verdict == "unproven" {
            stop_accounts(tx, id, "not_proven", found).await?;
        }
        Ok(())
    }

    /// Connector, outside reference and content of a genuine statement about inbound money.
    fn heard(
        &self,
        statement: String,
        now: proofs::Instant,
    ) -> Result<(String, String, InboundSeen), Fault> {
        let (stamp, keys) = &self.outside.connectors;
        let expected = Expected {
            issuer: stamp.issuer.as_str(),
            audience: stamp.audience.as_str(),
            cell: &stamp.cell,
            env: stamp.env,
            now,
            tolerance: Tolerance::default(),
        };
        let checked = Statement::received(statement)
            .check::<Connector>(&expected, keys, RegisterEntry::entered)
            .map_err(|_| Fault::Signature)?;
        let body = checked.body();
        let Seen::Inbound(seen) = &body.seen else {
            return Err(Fault::Form);
        };
        Ok((
            body.connector.as_str().into(),
            body.external_ref.as_str().into(),
            seen.clone(),
        ))
    }

    /// Takes the statement of a connector program about money that came in (checks 1 to 3,
    /// SAF-017). It counts for the movement only if the original message says the same.
    ///
    /// # Errors
    /// [`Fault::Signature`] for a statement that is not genuine.
    pub async fn inbound(
        &self,
        movement: &str,
        statement: String,
        now: proofs::Instant,
    ) -> Result<(), Fault> {
        let (connector, external, seen) = self.heard(statement, now)?;
        let (connector, external) = (connector.as_str(), external.as_str());
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        let mut found = Found::new();
        let m = load(&tx, movement).await?.ok_or(Fault::Missing)?;
        if !booked(&tx, movement).await? {
            return Err(Fault::Missing);
        }
        let amount = seen.amount.minor_units();
        let original = "SELECT 1 FROM watch.original WHERE connector = $1 AND external_ref = $2 \
                        AND amount = $3 AND currency = $4 AND to_hash = $5";
        let (signed_amount, to) = (
            i64::try_from(amount).map_err(|_| Fault::Form)?,
            Hash::of(seen.to.as_str().as_bytes()),
        );
        let values: [&(dyn tokio_postgres::types::ToSql + Sync); 5] = [
            &connector,
            &external,
            &signed_amount,
            &seen.currency.write(),
            &to.as_bytes().as_slice(),
        ];
        if tx.query_opt(original, &values).await.map_err(db)?.is_none() {
            found.insert(("original_differs", format!("connector:{connector}")));
        }
        let reference = format!("inbound/{connector}/{external}");
        let good = found.is_empty()
            && m.kind == "bank_transfer_in"
            && amount == m.amount
            && seen.currency.write() == m.currency
            && names(&tx, &m, seen.to.as_str()).await?
            && fit(&tx, movement, &m).await?
            && once(&tx, &reference, movement).await?;
        let update =
            "UPDATE watch.movement SET verdict = $2, connector = $3 WHERE id = $1::text::uuid";
        let verdict = if good { "proven" } else { "false" };
        tx.execute(update, &[&movement, &verdict, &connector])
            .await
            .map_err(db)?;
        if !good {
            stop_accounts(&tx, movement, "not_proven", &mut found).await?;
        }
        Self::note(&tx, &found).await?;
        tx.commit().await.map_err(db)?;
        drop(client);
        self.react(found).await
    }

    /// The second delivery of the bank or network names money that came in (SAF-015).
    ///
    /// # Errors
    /// [`Fault::Store`].
    pub async fn bank_confirms(
        &self,
        connector: &str,
        external_ref: &str,
        amount: u64,
    ) -> Result<bool, Fault> {
        let sql = "UPDATE watch.movement SET confirmed = true WHERE amount = $2 AND id = \
                   (SELECT movement FROM watch.used_reference WHERE reference = $1)";
        let reference = format!("inbound/{connector}/{external_ref}");
        let amount = i64::try_from(amount).map_err(|_| Fault::Form)?;
        let done = self
            .db
            .lock()
            .await
            .execute(sql, &[&reference, &amount])
            .await;
        Ok(done.map_err(db)? == 1)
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
            stop_accounts(&tx, row.get(0), "not_proven", &mut found).await?;
        }
        Self::note(&tx, &found).await?;
        tx.commit().await.map_err(db)?;
        drop(client);
        self.react(found).await
    }
}

/// Marks the accounts of a movement to be stopped.
async fn stop_accounts(
    tx: &Transaction<'_>,
    id: &str,
    kind: &'static str,
    found: &mut Found,
) -> Result<(), Fault> {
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
