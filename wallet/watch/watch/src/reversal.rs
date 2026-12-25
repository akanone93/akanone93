// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A reversal by its own definition (MOV-042, LED-022, proofs §13): the mirror of the journal of
//! a proven movement, once, signed by two of the staff over its complete content.

use proofs::{Hash, Object, StaffContent, StaffKind, Value, Word as _};
use tokio_postgres::Transaction;
use wallet_verify::roots::Signer;
use wallet_verify::{Archive, Fault, put, text};

use crate::verdict::{Movement, Unseal, load, once};
use crate::{Keyring, Watch, db};

/// The journal of the reversal and the one that it names.
async fn journals(tx: &Transaction<'_>, id: &str) -> Result<Option<(String, String)>, Fault> {
    let sql = "SELECT id::text, reverses::text FROM watch.journal WHERE movement = $1::text::uuid";
    let rows = tx.query(sql, &[&id]).await.map_err(db)?;
    let [row] = rows.as_slice() else {
        return Ok(None);
    };
    Ok(row.get::<_, Option<String>>(1).map(|of| (row.get(0), of)))
}

/// The same accounts and amounts on the opposite sides, and nothing more or less.
async fn mirrors(tx: &Transaction<'_>, journal: &str, of: &str) -> Result<bool, Fault> {
    let sql = "WITH a AS (SELECT account, side, amount, currency FROM watch.line WHERE journal = $1::text::uuid), \
               b AS (SELECT account, CASE side WHEN 'debit' THEN 'credit' ELSE 'debit' END AS side, amount, currency \
                     FROM watch.line WHERE journal = $2::text::uuid) \
               SELECT EXISTS (SELECT 1 FROM a) AND NOT EXISTS (SELECT * FROM a EXCEPT ALL SELECT * FROM b) \
                  AND NOT EXISTS (SELECT * FROM b EXCEPT ALL SELECT * FROM a)";
    Ok(tx
        .query_one(sql, &[&journal, &of])
        .await
        .map_err(db)?
        .get(0))
}

impl Keyring {
    /// Whether two different staff with the right have signed exactly this reversal.
    fn two_staff(&self, plain: &[u8], complete: &str, id: &str, m: &Movement) -> Option<()> {
        let mut proof = Object::read(plain, 32 * 1024).ok()?;
        let content = text(&mut proof, "content").ok()?;
        let mut pair = |who: &str, with: &str| {
            Some((text(&mut proof, who).ok()?, text(&mut proof, with).ok()?))
        };
        let first = pair("first", "first_signature")?;
        let second = pair("second", "second_signature")?;
        proof.finish().ok()?;
        let signed = StaffContent::read(content.as_bytes()).ok()?;
        let fits = signed.kind == StaffKind::Reversal
            && signed.reference.as_str() == id
            && signed.digest == Hash::of(complete.as_bytes())
            && signed.amount.map(proofs::Amount::minor_units) == Some(m.amount)
            && signed.currency.as_ref().map(proofs::Currency::write) == Some(m.currency.clone())
            && signed.not_before.as_millis() <= m.created_ms
            && m.created_ms < signed.expires.as_millis();
        let good = |(staff, signature): &(String, String)| {
            crate::hex(signature).is_some_and(|s| self.staff.signed(staff, content.as_bytes(), &s))
        };
        (fits && first.0 != second.0 && good(&first) && good(&second)).then_some(())
    }
}

/// The complete content of a reversal, which the staff sign by its digest.
fn complete(id: &str, original: &str, m: &Movement) -> Result<String, Fault> {
    let mut object = Object::new();
    for (name, value) in [
        ("movement", id.to_owned()),
        ("original", original.to_owned()),
        ("amount", m.amount.write()),
        ("currency", m.currency.clone()),
    ] {
        put(&mut object, name, value)?;
    }
    object
        .put("v", Value::Text("1".into()))
        .map_err(|_| Fault::Form)?;
    Ok(object.write())
}

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    pub(crate) async fn reversal(
        &self,
        tx: &Transaction<'_>,
        id: &str,
        m: &Movement,
    ) -> Result<&'static str, Fault> {
        let Some((journal, of)) = journals(tx, id).await? else {
            return Ok("false");
        };
        let sql = "SELECT m.id::text, m.verdict FROM watch.journal j JOIN watch.movement m ON m.id = j.movement \
                   WHERE j.id = $1::text::uuid";
        let Some(row) = tx.query_opt(sql, &[&of]).await.map_err(db)? else {
            return Ok("unproven");
        };
        let original: String = row.get(0);
        match row.get::<_, &str>(1) {
            "proven" => {}
            "waiting" => return Ok("waiting"),
            _ => return Ok("unproven"),
        }
        let before = load(tx, &original).await?.ok_or(Fault::Missing)?;
        if m.currency != before.currency || m.amount > before.total {
            return Ok("false");
        }
        // A part of a movement has no definition here.
        if !mirrors(tx, &journal, &of).await? {
            return Ok(if m.amount < before.amount {
                "unproven"
            } else {
                "false"
            });
        }
        let sql = "SELECT sealed FROM watch.proof WHERE movement = $1::text::uuid";
        let Some(row) = tx.query_opt(sql, &[&id]).await.map_err(db)? else {
            return Ok("waiting");
        };
        let this = crate::ids::prefixed("mov_", id)?;
        let whole = complete(&this, &crate::ids::prefixed("mov_", &original)?, m)?;
        let signed = self
            .outside
            .unseal
            .open(row.get(0))
            .ok()
            .and_then(|plain| self.outside.keys.two_staff(&plain, &whole, &this, m));
        let first = signed.is_some() && once(tx, &format!("reversal/{of}"), id).await?;
        Ok(if first { "proven" } else { "false" })
    }
}
