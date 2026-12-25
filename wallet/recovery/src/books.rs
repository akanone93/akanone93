// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The books of the watch, read by column name. Only proven movements count: what has no
//! verdict `proven` neither raises nor lowers a balance (RCV-006, RCV-008).

use tokio_postgres::{Client, IsolationLevel, Transaction};

use crate::{Fault, db};

/// One account as the proven movements leave it.
#[derive(Clone, PartialEq, Eq)]
pub struct Account {
    /// The account.
    pub id: String,
    /// The owner's reference; none for an account of the institution.
    pub owner: Option<String>,
    /// The currency.
    pub currency: String,
    /// Credits less debits of proven movements, in minor units.
    pub balance: i64,
}

/// One proven line of a wallet.
#[derive(Clone, PartialEq, Eq)]
pub struct Line {
    /// The wallet's account.
    pub account: String,
    /// The movement.
    pub movement: String,
    /// When the movement was made.
    pub created_ms: u64,
    /// Whether money came in.
    pub incoming: bool,
    /// Minor units.
    pub amount: u64,
    /// The type of the movement.
    pub kind: String,
}

const ACCOUNTS: &str = "SELECT a.id::text, a.owner, a.currency, \
    coalesce(sum(CASE WHEN m.id IS NULL THEN 0 WHEN l.side = 'credit' THEN l.amount ELSE -l.amount END), 0)::bigint \
    FROM watch.account a LEFT JOIN watch.line l ON l.account = a.id \
    LEFT JOIN watch.journal j ON j.id = l.journal \
    LEFT JOIN watch.movement m ON m.id = j.movement AND m.verdict = 'proven' \
    GROUP BY a.id ORDER BY a.id";

const LINES: &str = "SELECT l.account::text, m.id::text, m.created_ms, l.side = 'credit', l.amount, m.type \
    FROM watch.movement m JOIN watch.journal j ON j.movement = m.id \
    JOIN watch.line l ON l.journal = j.id JOIN watch.account a ON a.id = l.account \
    WHERE m.verdict = 'proven' AND m.created_ms >= $1 AND a.owner IS NOT NULL \
    ORDER BY l.account, m.created_ms, m.id, l.journal, l.line_no";

/// A transaction that sees the books at one moment.
pub(crate) async fn snapshot(books: &mut Client) -> Result<Transaction<'_>, Fault> {
    let build = books.build_transaction().read_only(true);
    let build = build.isolation_level(IsolationLevel::RepeatableRead);
    build.start().await.map_err(db)
}

/// Every account with its proven balance.
pub(crate) async fn accounts(tx: &Transaction<'_>) -> Result<Vec<Account>, Fault> {
    let rows = tx.query(ACCOUNTS, &[]).await.map_err(db)?;
    let account = |row: &tokio_postgres::Row| Account {
        id: row.get(0),
        owner: row.get(1),
        currency: row.get(2),
        balance: row.get(3),
    };
    Ok(rows.iter().map(account).collect())
}

/// The proven lines of all wallets from `since_ms` on, ordered by account and time.
pub(crate) async fn lines(tx: &Transaction<'_>, since_ms: u64) -> Result<Vec<Line>, Fault> {
    let since = i64::try_from(since_ms).map_err(|_| Fault::Form)?;
    let rows = tx.query(LINES, &[&since]).await.map_err(db)?;
    let number = |value: i64| u64::try_from(value).map_err(|_| Fault::Form);
    rows.iter()
        .map(|row| {
            Ok(Line {
                account: row.get(0),
                movement: row.get(1),
                created_ms: number(row.get(2))?,
                incoming: row.get(3),
                amount: number(row.get(4))?,
                kind: row.get(5),
            })
        })
        .collect()
}
