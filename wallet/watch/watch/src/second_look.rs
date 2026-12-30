// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The second look (watch §4.8): changes of the classes `S3` and `S4` from the change stream
//! only, with digest and text computed here from the complete content, and the signatures and
//! objections of the console, numbered without gaps.

use std::collections::BTreeMap;

use proofs::{Hash, Object, StaffContent, Word as _};
use serde_json::Value as Json;
use tokio_postgres::Transaction;
use wallet_verify::roots::Signer;
use wallet_verify::{Archive, ENTRY_LIMIT, Fault};

use crate::verdict::Unseal;
use crate::{StaffKeys, Watch, db};

/// One field of a change, with the value before and after where the content has them.
#[derive(Clone, PartialEq, Eq)]
pub struct Field {
    /// Name of the member, without `old_` or `new_`.
    pub name: String,
    /// The value before; nothing if the content does not say it.
    pub old: Option<Vec<String>>,
    /// The value after; nothing for a member that only has a value before.
    pub new: Option<Vec<String>>,
}

/// A change as the console shows it. Everything is computed by the watch.
pub struct ShownChange {
    /// `S3` or `S4`.
    pub class: String,
    /// The bytes that an approver signs.
    pub content: String,
    /// The digest of the complete content.
    pub digest: Hash,
    /// Every member of the complete content.
    pub fields: Vec<Field>,
    /// Whether money ever went to the destination of the change; nothing without one.
    pub money_went_before: Option<bool>,
    /// How often this person has asked for this operation in 30 days, this one included.
    pub asked_this_month: i64,
}

/// A signature or objection as `staff` fetches it.
#[derive(Clone, PartialEq, Eq)]
pub struct Given {
    /// Number, rising without gaps.
    pub n: u64,
    /// The change.
    pub change: String,
    /// Who.
    pub staff: String,
    /// An objection, which ends the change.
    pub objection: bool,
    /// The signature: over the content, or over `object ` and the content.
    pub signature: Vec<u8>,
}

/// Whether a character shows as what it is: no control, no change of direction, nothing that
/// takes no room.
fn visible(c: char) -> bool {
    !c.is_control()
        && !matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

fn values(value: &Json) -> Result<Vec<String>, Fault> {
    let one = |v: &Json| match v.as_str() {
        Some(text) if text.chars().all(visible) => Ok(text.to_owned()),
        _ => Err(Fault::Form),
    };
    match value {
        Json::Array(all) => all.iter().map(one).collect(),
        single => Ok(vec![one(single)?]),
    }
}

/// The signed content and every field, if the two agree: the digest is that of the complete
/// content, and amount, currency and destination are the same in both.
pub(crate) fn shown(content: &str, complete: &str) -> Result<(StaffContent, Vec<Field>), Fault> {
    let signed = StaffContent::read(content.as_bytes()).map_err(|_| Fault::Form)?;
    signed
        .compare(complete.as_bytes())
        .map_err(|_| Fault::Broken)?;
    // The canonical form is checked first: one text for each value, no member twice.
    Object::read(complete.as_bytes(), ENTRY_LIMIT).map_err(|_| Fault::Form)?;
    let members: BTreeMap<String, Json> =
        serde_json::from_str(complete).map_err(|_| Fault::Form)?;
    let said = |name: &str| members.get(name).and_then(Json::as_str).map(str::to_owned);
    let stated = [
        ("amount", signed.amount.map(|a| a.write())),
        (
            "currency",
            signed.currency.as_ref().map(proofs::Word::write),
        ),
        ("to", signed.to.as_ref().map(proofs::Word::write)),
    ];
    if stated.iter().any(|(name, value)| said(name) != *value) {
        return Err(Fault::Broken);
    }
    let mut fields: BTreeMap<&str, Field> = BTreeMap::new();
    for (member, value) in &members {
        if !member.chars().all(visible) {
            return Err(Fault::Form);
        }
        let (name, before) = match (member.strip_prefix("old_"), member.strip_prefix("new_")) {
            (Some(name), _) => (name, true),
            (None, name) => (name.unwrap_or(member), false),
        };
        let field = fields.entry(name).or_insert_with(|| Field {
            name: name.to_owned(),
            old: None,
            new: None,
        });
        let side = if before {
            &mut field.old
        } else {
            &mut field.new
        };
        // Two members that would stand in one place would hide one of them.
        if side.replace(values(value)?).is_some() {
            return Err(Fault::Form);
        }
    }
    Ok((signed, fields.into_values().collect()))
}

const WENT: &str = "SELECT EXISTS (SELECT 1 FROM watch.account_name n JOIN watch.movement m \
    ON m.destination = n.account WHERE n.hash = $1) \
    OR EXISTS (SELECT 1 FROM watch.original WHERE to_hash = $1)";
const ASKED: &str = "SELECT count(*) FROM watch.change WHERE prepared_by = $1 AND op = $2 \
    AND seen_at > clock_timestamp() - interval '30 days'";
const AFTER: &str = "SELECT n, change::text, staff, objection, signature FROM watch.change_signature \
    WHERE n > $1 ORDER BY n LIMIT 1000";

struct Row {
    class: String,
    content: String,
    complete: String,
    prepared_by: String,
    open: bool,
}

async fn change(tx: &Transaction<'_>, id: &str, now: i64) -> Result<Row, Fault> {
    let sql = "SELECT class, content, complete, prepared_by, NOT objected AND expires_ms > $2 \
               FROM watch.change WHERE id = $1::text::uuid";
    let row = tx.query_opt(sql, &[&id, &now]).await.map_err(db)?;
    let row = row.ok_or(Fault::Missing)?;
    Ok(Row {
        class: row.get(0),
        content: row.get(1),
        complete: row.get(2),
        prepared_by: row.get(3),
        open: row.get(4),
    })
}

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    async fn millis(&self) -> Result<i64, Fault> {
        i64::try_from(self.now().await?).map_err(|_| Fault::Form)
    }

    /// The open changes of the classes `S3` and `S4`, the oldest first.
    ///
    /// # Errors
    /// [`Fault::Store`].
    pub async fn open_changes(&self) -> Result<Vec<String>, Fault> {
        let now = self.millis().await?;
        let sql = "SELECT id::text FROM watch.change WHERE NOT objected AND expires_ms > $1 \
                   ORDER BY seen_at LIMIT 1000";
        let rows = self.db.lock().await.query(sql, &[&now]).await.map_err(db)?;
        Ok(rows.iter().map(|r| r.get(0)).collect())
    }

    /// A change with digest and text computed from its complete content (SAF-044).
    ///
    /// # Errors
    /// [`Fault::Missing`] for no such change; [`Fault::Broken`] or [`Fault::Form`] if what
    /// would be signed is not what would be shown.
    pub async fn shown_change(&self, id: &str) -> Result<ShownChange, Fault> {
        let now = self.millis().await?;
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        let row = change(&tx, id, now).await?;
        let (signed, fields) = shown(&row.content, &row.complete)?;
        let mut went = None;
        if let Some(to) = &signed.to {
            let hash = Hash::of(to.write().as_bytes());
            let found = tx.query_one(WENT, &[&hash.as_bytes().as_slice()]).await;
            went = Some(found.map_err(db)?.get(0));
        }
        let asked = tx
            .query_one(ASKED, &[&row.prepared_by, &signed.op.write()])
            .await;
        Ok(ShownChange {
            class: row.class,
            digest: Hash::of(row.complete.as_bytes()),
            content: row.content,
            fields,
            money_went_before: went,
            asked_this_month: asked.map_err(db)?.get(0),
        })
    }

    /// Keeps the approval or objection that a person has given in the console. The same one a
    /// second time returns its number.
    ///
    /// # Errors
    /// [`Fault::Signature`] without a good signature, or for an approval by the preparer;
    /// [`Fault::Twice`] for a change that has ended; the faults of [`Watch::shown_change`] for
    /// an approval.
    pub async fn give(
        &self,
        id: &str,
        staff: &str,
        objection: bool,
        signature: &[u8],
        keys: &impl StaffKeys,
    ) -> Result<u64, Fault> {
        let now = self.millis().await?;
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        // The counter is held until the end: numbers are seen in their order, without gaps.
        let held = "SELECT n FROM watch.counter WHERE name = 'signature' FOR UPDATE";
        let last: i64 = tx.query_one(held, &[]).await.map_err(db)?.get(0);
        let row = change(&tx, id, now).await?;
        let signed = if objection {
            format!("object {}", row.content)
        } else {
            shown(&row.content, &row.complete)?;
            row.content.clone()
        };
        if (!objection && staff == row.prepared_by)
            || !keys.signed(staff, signed.as_bytes(), signature)
        {
            return Err(Fault::Signature);
        }
        let same = "SELECT n FROM watch.change_signature WHERE change = $1::text::uuid \
                    AND staff = $2 AND objection = $3";
        let before = tx.query_opt(same, &[&id, &staff, &objection]).await;
        if let Some(before) = before.map_err(db)? {
            return u64::try_from(before.get::<_, i64>(0)).map_err(|_| Fault::Form);
        }
        if !row.open {
            return Err(Fault::Twice);
        }
        let n = last.checked_add(1).ok_or(Fault::Form)?;
        let insert = "INSERT INTO watch.change_signature (n, change, staff, objection, signature) \
                      VALUES ($1, $2::text::uuid, $3, $4, $5)";
        tx.execute(insert, &[&n, &id, &staff, &objection, &signature])
            .await
            .map_err(db)?;
        let next = "UPDATE watch.counter SET n = $1 WHERE name = 'signature'";
        tx.execute(next, &[&n]).await.map_err(db)?;
        if objection {
            let end = "UPDATE watch.change SET objected = true WHERE id = $1::text::uuid";
            tx.execute(end, &[&id]).await.map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        u64::try_from(n).map_err(|_| Fault::Form)
    }

    /// `watch.WatchSignatures`: every signature and objection after number `after`, in order
    /// and without gaps, also after an interruption (SAF-046).
    ///
    /// # Errors
    /// [`Fault::Store`].
    pub async fn signatures(&self, after: u64) -> Result<Vec<Given>, Fault> {
        let after = i64::try_from(after).map_err(|_| Fault::Form)?;
        let rows = self.db.lock().await.query(AFTER, &[&after]).await;
        let one = |r: &tokio_postgres::Row| {
            Ok(Given {
                n: u64::try_from(r.get::<_, i64>(0)).map_err(|_| Fault::Form)?,
                change: r.get(1),
                staff: r.get(2),
                objection: r.get(3),
                signature: r.get(4),
            })
        };
        rows.map_err(db)?.iter().map(one).collect()
    }
}
