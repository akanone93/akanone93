// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The books of the watch, written from the changed rows alone (SAF-011, SAF-020).

use std::collections::{BTreeMap, BTreeSet};

use proofs::{Hash, Word as _};
use tokio_postgres::Transaction;
use tokio_postgres::types::ToSql;
use wallet_tap::Told;
use wallet_verify::Fault;
use wallet_verify::roots::Signer;

use crate::verdict::Unseal;
use crate::{Watch, db};

/// What the books found while they were written: kind of finding, scope to stop.
pub(crate) type Found = BTreeSet<(&'static str, String)>;

/// The columns of a row by name.
pub(crate) struct Columns<'a>(BTreeMap<&'a str, &'a str>);

impl<'a> Columns<'a> {
    fn of(row: &'a [(String, String)]) -> Self {
        Self(row.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect())
    }

    fn text(&self, name: &str) -> Result<&'a str, Fault> {
        self.0.get(name).copied().ok_or(Fault::Form)
    }

    fn number(&self, name: &str) -> Result<i64, Fault> {
        self.text(name)?.parse().map_err(|_| Fault::Form)
    }
}

/// One statement whose parameters are texts that the database casts.
async fn write(tx: &Transaction<'_>, sql: &str, values: &[&str]) -> Result<u64, Fault> {
    let values: Vec<&(dyn ToSql + Sync)> = values
        .iter()
        .map(|v| -> &(dyn ToSql + Sync) { v })
        .collect();
    tx.execute(sql, &values).await.map_err(db)
}

const ACCOUNT: &str =
    "INSERT INTO watch.account VALUES ($1::text::uuid, nullif($2, ''), $3) ON CONFLICT DO NOTHING";
const SAME_OWNER: &str = "SELECT 1 FROM watch.account WHERE id = $1::text::uuid AND owner IS NOT DISTINCT FROM nullif($2, '')";
const JOURNAL: &str =
    "INSERT INTO watch.journal VALUES ($1::text::uuid, $2::text::uuid, nullif($3, '')::uuid)";
const LINE: &str = "INSERT INTO watch.line VALUES ($1::text::uuid, $2::text::int, $3::text::uuid, $4, \
                    $5::text::bigint, $6, nullif($7, '')::bigint)";
const SAME_LINE: &str = "SELECT 1 FROM watch.line WHERE journal = $1::text::uuid AND line_no = $2::text::int \
                         AND account = $3::text::uuid AND side = $4 AND amount = $5::text::bigint AND currency = $6";
const MOVEMENT: &str = "INSERT INTO watch.movement (id, type, party, source, destination, destination_party, \
    currency, amount, total, created_ms) VALUES ($1::text::uuid, $2, $3, $4::text::uuid, $5::text::uuid, $6, $7, \
    $8::text::bigint, $9::text::bigint, $10::text::bigint)";
const SAME_MOVEMENT: &str = "SELECT 1 FROM watch.movement WHERE id = $1::text::uuid AND type = $2 AND party = $3 \
    AND source = $4::text::uuid AND destination = $5::text::uuid AND destination_party = $6 AND currency = $7 \
    AND amount = $8::text::bigint AND total = $9::text::bigint AND created_ms = $10::text::bigint";
const HOLD: &str = "INSERT INTO watch.hold VALUES ($1::text::uuid, $2::text::uuid, $3::text::bigint, \
                    nullif($4, '')::uuid) ON CONFLICT (id) DO UPDATE SET open = excluded.open";

async fn same(tx: &Transaction<'_>, sql: &str, values: &[&str]) -> Result<bool, Fault> {
    write(tx, sql, values).await.map(|rows| rows == 1)
}

/// The scope that stops the module of a table.
fn module(table: &str) -> String {
    format!("module:{}", table.split('.').next().unwrap_or(table))
}

fn account_scope(uuid: &str) -> Result<String, Fault> {
    Ok(format!("account:{}", crate::ids::account(uuid)?))
}

async fn account(
    tx: &Transaction<'_>,
    kind: &str,
    new: &Columns<'_>,
    found: &mut Found,
) -> Result<(), Fault> {
    let owner = new.text("owner_ref").unwrap_or("");
    let id = new.text("id")?;
    if kind == "insert" {
        write(tx, ACCOUNT, &[id, owner, new.text("currency")?]).await?;
    }
    if !same(tx, SAME_OWNER, &[id, owner]).await? {
        found.insert(("owner_changed", account_scope(id)?));
    }
    Ok(())
}

async fn line(
    tx: &Transaction<'_>,
    kind: &str,
    new: &Columns<'_>,
    found: &mut Found,
) -> Result<(), Fault> {
    let account = new.text("account_id")?;
    let fixed = [
        new.text("journal_id")?,
        new.text("line_no")?,
        account,
        new.text("side")?,
        new.text("amount")?,
        new.text("currency")?,
    ];
    if kind == "insert" {
        let [journal, line_no, _, side, amount, currency] = fixed;
        let seq = new.text("account_seq").unwrap_or("");
        let all = [journal, line_no, account, side, amount, currency, seq];
        // A number or place that is taken: the line was put there a second time.
        let free = "SELECT 1 FROM watch.line WHERE (journal = $1::text::uuid AND line_no = $2::text::int) \
                    OR (account = $3::text::uuid AND account_seq = nullif($4, '')::bigint)";
        let taken = [journal, line_no, account, seq];
        if write(tx, free, &taken).await? > 0 {
            found.insert(("line_again", account_scope(account)?));
        } else {
            write(tx, LINE, &all).await?;
        }
    } else if !same(tx, SAME_LINE, &fixed).await? {
        found.insert(("line_changed", account_scope(account)?));
    }
    Ok(())
}

async fn movement(
    tx: &Transaction<'_>,
    kind: &str,
    new: &Columns<'_>,
    found: &mut Found,
) -> Result<(), Fault> {
    let names = [
        "id",
        "movement_type",
        "party",
        "source",
        "destination",
        "destination_party",
        "currency",
        "amount",
        "total",
        "created_ms",
    ];
    // An outside payment has no receiving party: the column is empty then.
    let values: Result<Vec<_>, _> = names
        .iter()
        .map(|n| match *n {
            "destination_party" => Ok(new.text(n).unwrap_or("")),
            _ => new.text(n),
        })
        .collect();
    let values = values?;
    if kind == "insert" {
        write(tx, MOVEMENT, &values).await?;
    } else if !same(tx, SAME_MOVEMENT, &values).await? {
        found.insert(("movement_changed", "module:movement".into()));
    }
    Ok(())
}

/// The number by which a signed content names an account, as a hash (SAF-063). A wallet that
/// has no account yet has nothing to be named.
async fn name(tx: &Transaction<'_>, new: &Columns<'_>) -> Result<(), Fault> {
    if let Ok(account) = new.text("account_id") {
        let hash = Hash::of(new.text("number")?.as_bytes());
        let sql =
            "INSERT INTO watch.account_name VALUES ($1, $2::text::uuid) ON CONFLICT DO NOTHING";
        tx.execute(sql, &[&hash.as_bytes().as_slice(), &account])
            .await
            .map_err(db)?;
    }
    Ok(())
}

/// A change of the classes `S3` and `S4`, as the second look shows it. It is never changed, and
/// what would be signed must be what would be shown.
async fn staff_change(
    tx: &Transaction<'_>,
    kind: &str,
    new: &Columns<'_>,
    found: &mut Found,
) -> Result<(), Fault> {
    let class = new.text("class")?;
    if class != "S3" && class != "S4" {
        return Ok(());
    }
    let (id, content) = (new.text("id")?, new.text("content")?);
    let (complete, by) = (new.text("complete")?, new.text("prepared_by")?);
    if kind == "insert" {
        let shown = crate::second_look::shown(content, complete);
        let (op, expires) = if let Ok((signed, _)) = &shown {
            (signed.op.write(), signed.expires.as_millis().to_string())
        } else {
            found.insert(("change_differs", "module:staff".into()));
            (String::new(), i64::MAX.to_string())
        };
        let sql = "INSERT INTO watch.change (id, class, op, content, complete, prepared_by, \
                   expires_ms) VALUES ($1::text::uuid, $2, $3, $4, $5, $6, $7::text::bigint)";
        write(tx, sql, &[id, class, &op, content, complete, by, &expires]).await?;
    } else {
        let sql = "SELECT 1 FROM watch.change WHERE id = $1::text::uuid AND class = $2 \
                   AND content = $3 AND complete = $4 AND prepared_by = $5";
        if !same(tx, sql, &[id, class, content, complete, by]).await? {
            found.insert(("change_altered", "module:staff".into()));
        }
    }
    Ok(())
}

/// The part that changed a table that is a decoy.
async fn decoy_tables(
    tx: &Transaction<'_>,
    rows: &[Told],
    causes: &BTreeMap<&str, &str>,
    found: &mut Found,
) -> Result<(), Fault> {
    let tables: Vec<&str> = rows.iter().map(|r| r.table.as_str()).collect();
    let sql = "SELECT reference FROM watch.decoy WHERE kind = 'table' AND reference = ANY ($1)";
    for decoy in tx.query(sql, &[&tables]).await.map_err(db)? {
        let decoy: &str = decoy.get(0);
        for told in rows.iter().filter(|r| r.table == decoy) {
            let columns = Columns::of(&told.new);
            let part = columns.text("cause_id").ok().and_then(|id| causes.get(id));
            let subject = part.map_or_else(|| module(decoy), |part| format!("part:{part}"));
            found.insert(("decoy_touched", subject));
        }
    }
    Ok(())
}

/// Which part changed which table, for the damage report; a row without a cause has no part.
async fn keep_changes(
    tx: &Transaction<'_>,
    rows: &[Told],
    causes: &BTreeMap<&str, &str>,
) -> Result<(), Fault> {
    let (mut tables, mut kinds, mut parts, mut movements) = (vec![], vec![], vec![], vec![]);
    for told in rows.iter().filter(|r| !r.table.starts_with("kit.")) {
        let columns = Columns::of(&told.new);
        tables.push(told.table.as_str());
        kinds.push(told.kind.as_str());
        parts.push(
            columns
                .text("cause_id")
                .ok()
                .and_then(|id| causes.get(id))
                .copied(),
        );
        movements.push(match told.table.as_str() {
            "movement.movement" => columns.text("id").ok(),
            "ledger.journal" => columns.text("movement_id").ok(),
            _ => None,
        });
    }
    let sql = "INSERT INTO watch.change_row (table_name, kind, part, movement) \
               SELECT t, k, p, m::uuid FROM unnest($1::text[], $2::text[], $3::text[], $4::text[]) \
               AS c (t, k, p, m)";
    let values: [&(dyn ToSql + Sync); 4] = [&tables, &kinds, &parts, &movements];
    tx.execute(sql, &values).await.map_err(db).map(drop)
}

/// Nothing is removed from the books. A removed line also stops its account.
async fn removed(tx: &Transaction<'_>, told: &Told, found: &mut Found) -> Result<(), Fault> {
    found.insert(("row_removed", module(&told.table)));
    let old = Columns::of(&told.old);
    if told.table == "ledger.line" {
        let sql = "SELECT account::text FROM watch.line WHERE journal = $1::text::uuid AND line_no = $2::text::int";
        let key = [&old.text("journal_id")?, &old.text("line_no")?];
        for row in tx.query(sql, &[key[0], key[1]]).await.map_err(db)? {
            found.insert(("row_removed", account_scope(row.get(0))?));
        }
    }
    Ok(())
}

/// Enters one changed row; returns the movement that it touches.
async fn row(
    tx: &Transaction<'_>,
    told: &Told,
    found: &mut Found,
) -> Result<Option<String>, Fault> {
    let new = Columns::of(&told.new);
    let kind = told.kind.as_str();
    if kind != "insert" && kind != "update" {
        removed(tx, told, found).await?;
        return Ok(None);
    }
    match told.table.as_str() {
        "ledger.account" => account(tx, kind, &new, found).await?,
        "ledger.line" => line(tx, kind, &new, found).await?,
        "ledger.journal" if kind == "insert" => {
            let movement = new.text("movement_id")?;
            let reverses = new.text("reverses").unwrap_or("");
            write(tx, JOURNAL, &[new.text("id")?, movement, reverses]).await?;
            return Ok(Some(movement.to_owned()));
        }
        "ledger.journal" => {
            found.insert(("journal_changed", "module:ledger".into()));
        }
        "ledger.hold" => {
            let done = new.number("captured")?.checked_add(new.number("released")?);
            let open = done.and_then(|d| new.number("amount").ok()?.checked_sub(d));
            let open = open.ok_or(Fault::Form)?.to_string();
            let movement = new.text("movement_id").unwrap_or("");
            let values = [new.text("id")?, new.text("account_id")?, &open, movement];
            write(tx, HOLD, &values).await?;
        }
        "movement.movement" => movement(tx, kind, &new, found).await?,
        // Kept sealed; it is opened only while the movement is judged (SAF-019).
        "kit.sealed_proofs" => {
            let sealed = new.text("sealed")?.strip_prefix("\\x").ok_or(Fault::Form)?;
            let sql = "INSERT INTO watch.proof VALUES ($1::text::uuid, decode($2, 'hex'))";
            write(tx, sql, &[new.text("movement_id")?, sealed]).await?;
            return Ok(Some(new.text("movement_id")?.to_owned()));
        }
        "wallet.wallet" => name(tx, &new).await?,
        "staff.change" => staff_change(tx, kind, &new, found).await?,
        _ => {}
    }
    Ok(None)
}

/// Every changed row has a cause of its own transaction, of a part that may change the table
/// (SAF-020). A removed row and an emptied table are never an ordinary change.
async fn caused(
    tx: &Transaction<'_>,
    told: &Told,
    causes: &BTreeMap<&str, &str>,
    found: &mut Found,
) -> Result<(), Fault> {
    let columns = Columns::of(&told.new);
    let part = columns.text("cause_id").ok().and_then(|id| causes.get(id));
    let allowed = match part {
        Some(part) if told.kind == "insert" || told.kind == "update" => {
            let sql = "SELECT 1 FROM watch.may_change WHERE part = $1 AND table_name = $2";
            write(tx, sql, &[part, &told.table]).await? == 1
        }
        _ => false,
    };
    if !allowed {
        found.insert(("uncaused_change", module(&told.table)));
    }
    Ok(())
}

/// Rows added and changed, for each cause and table.
type Counts<'a> = BTreeMap<(&'a str, &'a str), (u64, u64)>;

/// Are exactly as many rows in the transaction as the database has counted for its cause
/// (SAF-020)? A row that is left out, added or counted for another cause is found.
fn counted(rows: &[Told], causes: &BTreeMap<&str, &str>, found: &mut Found) -> Result<(), Fault> {
    let (mut seen, mut told) = (Counts::new(), Counts::new());
    let more = |to: &mut u64, by: u64| {
        *to = to.checked_add(by).ok_or(Fault::Form)?;
        Ok::<_, Fault>(())
    };
    for row in rows {
        let new = Columns::of(&row.new);
        match (row.table.as_str(), row.kind.as_str()) {
            ("kit.causes" | "kit.changes", kind) if kind != "insert" => {
                found.insert(("row_removed", "module:kit".into()));
            }
            ("kit.causes", _) => {}
            ("kit.changes", _) => {
                let cause = new.text("cause_id")?;
                if !causes.contains_key(cause) {
                    found.insert(("uncaused_change", "module:kit".into()));
                }
                let of = told.entry((cause, new.text("relation")?)).or_default();
                let number = |n| u64::try_from(new.number(n)?).map_err(|_| Fault::Form);
                more(&mut of.0, number("added")?)?;
                more(&mut of.1, number("changed")?)?;
            }
            (table, kind @ ("insert" | "update")) => {
                let of = seen
                    .entry((new.text("cause_id").unwrap_or(""), table))
                    .or_default();
                more(
                    if kind == "insert" {
                        &mut of.0
                    } else {
                        &mut of.1
                    },
                    1,
                )?;
            }
            // A removal is a finding of its own.
            _ => {}
        }
    }
    told.retain(|_, numbers| *numbers != (0, 0));
    if causes.len() > 1 {
        found.insert(("uncaused_change", "module:kit".into()));
    }
    for (_, table) in seen
        .keys()
        .chain(told.keys())
        .filter(|k| seen.get(k) != told.get(k))
    {
        found.insert(("uncaused_change", module(table)));
    }
    Ok(())
}

impl<A: wallet_verify::Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    /// Writes the changes of one transaction into the books and judges what they move.
    pub(crate) async fn apply(&self, tx: &Transaction<'_>, rows: &[Told]) -> Result<Found, Fault> {
        let all = rows.first().map_or(0, |r| r.rows);
        // A transaction is taken whole: a row that is left out is a fault.
        if u64::try_from(rows.len()).ok() != Some(all)
            || rows.iter().zip(1..).any(|(r, n)| r.ord != n)
        {
            return Err(Fault::Missing);
        }
        let causes: BTreeMap<&str, &str> = rows
            .iter()
            .filter(|r| r.table == "kit.causes" && r.kind == "insert")
            .filter_map(|r| {
                let new = Columns::of(&r.new);
                Some((new.text("id").ok()?, new.text("part").ok()?))
            })
            .collect();
        let (mut found, mut moved) = (Found::new(), BTreeSet::new());
        counted(rows, &causes, &mut found)?;
        decoy_tables(tx, rows, &causes, &mut found).await?;
        let own = |r: &&Told| r.table != "kit.causes" && r.table != "kit.changes";
        for told in rows.iter().filter(own) {
            caused(tx, told, &causes, &mut found).await?;
            moved.extend(row(tx, told, &mut found).await?);
        }
        keep_changes(tx, rows, &causes).await?;
        for movement in moved {
            self.judge(tx, &movement, &mut found).await?;
        }
        Ok(found)
    }
}
