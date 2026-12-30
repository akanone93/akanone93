// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The comparison of the new cell with the books of the watch (RCV-006): every account, every
//! sum and every movement. One unit of difference keeps the cell closed; the database of the run
//! holds that rule.

use std::collections::{BTreeMap, BTreeSet};

use tokio_postgres::Client;

use crate::books::{self, Account};
use crate::ports::Engine;
use crate::replay::LOCK;
use crate::{Fault, db};

/// One thing that is not equal.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Difference {
    /// `account:<id>`, `movement:<id>` or `sum:<currency>:<whose>`.
    pub subject: String,
    /// What the watch's books give.
    pub expected: String,
    /// What the new cell has.
    pub found: String,
}

const ABSENT: &str = "absent";

/// Owner, currency and balance in one text, so that each of them must be equal.
fn shown(account: &Account) -> String {
    let owner = account.owner.as_deref().unwrap_or("institution");
    format!("{owner} {} {}", account.currency, account.balance)
}

fn by_subject(accounts: &[Account]) -> Result<BTreeMap<String, String>, Fault> {
    let mut all = BTreeMap::new();
    let mut sums: BTreeMap<String, i64> = BTreeMap::new();
    for account in accounts {
        all.insert(format!("account:{}", account.id), shown(account));
        let whose = match account.owner {
            Some(_) => "wallets",
            None => "institution",
        };
        let sum = sums
            .entry(format!("sum:{}:{whose}", account.currency))
            .or_default();
        *sum = sum.checked_add(account.balance).ok_or(Fault::Form)?;
    }
    all.extend(
        sums.into_iter()
            .map(|(subject, sum)| (subject, sum.to_string())),
    );
    Ok(all)
}

/// Where two maps are not equal; a key that one lacks is shown as absent.
fn differences(
    expected: &BTreeMap<String, String>,
    found: &BTreeMap<String, String>,
) -> Vec<Difference> {
    let keys: BTreeSet<&String> = expected.keys().chain(found.keys()).collect();
    let value = |map: &BTreeMap<String, String>, key: &String| {
        map.get(key).map_or_else(|| ABSENT.to_owned(), Clone::clone)
    };
    keys.into_iter()
        .filter(|key| expected.get(*key) != found.get(*key))
        .map(|key| Difference {
            subject: key.clone(),
            expected: value(expected, key),
            found: value(found, key),
        })
        .collect()
}

/// The loss accounts, which the watch does not know, and the losses that the run has booked.
async fn add_losses(state: &Client, accounts: &mut Vec<Account>) -> Result<(), Fault> {
    let sql = "SELECT id::text, currency FROM recovery.account WHERE loss";
    for row in state.query(sql, &[]).await.map_err(db)? {
        let id: String = row.get(0);
        if !accounts.iter().any(|a| a.id == id) {
            accounts.push(Account {
                id,
                owner: None,
                currency: row.get(1),
                balance: 0,
            });
        }
    }
    let sql = "SELECT loss_account::text, clearing::text, amount FROM recovery.loss";
    for row in state.query(sql, &[]).await.map_err(db)? {
        let amount: i64 = row.get(2);
        for (id, change) in [
            (row.get(0), amount.checked_neg()),
            (row.get(1), Some(amount)),
        ] {
            let id: &str = id;
            let account = accounts.iter_mut().find(|a| a.id == id);
            let account = account.ok_or(Fault::Differs)?;
            let change = change.ok_or(Fault::Form)?;
            account.balance = account.balance.checked_add(change).ok_or(Fault::Form)?;
        }
    }
    Ok(())
}

/// What the watch's books say the new cell must hold.
async fn expected(books: &mut Client, state: &Client) -> Result<BTreeMap<String, String>, Fault> {
    let tx = books::snapshot(books).await?;
    let mut accounts = books::accounts(&tx).await?;
    let sql = "SELECT m.id::text FROM watch.movement m WHERE m.verdict = 'proven' \
               AND EXISTS (SELECT 1 FROM watch.journal j WHERE j.movement = m.id)";
    let movements = tx.query(sql, &[]).await.map_err(db)?;
    tx.commit().await.map_err(db)?;
    add_losses(state, &mut accounts).await?;
    let mut all = by_subject(&accounts)?;
    for row in movements {
        all.insert(format!("movement:{}", row.get::<_, &str>(0)), "held".into());
    }
    Ok(all)
}

/// What the new cell holds.
async fn found(engine: &impl Engine) -> Result<BTreeMap<String, String>, Fault> {
    let mut all = by_subject(&engine.balances().await?)?;
    for key in engine.held().await? {
        if let Some(id) = key.strip_prefix("movement/") {
            all.insert(format!("movement:{id}"), "held".into());
        }
    }
    Ok(all)
}

/// Compares and stores the result. The answer is what differs; nothing means equal to the last
/// unit.
///
/// # Errors
/// [`Fault::Busy`] while a run replays, [`Fault::Database`], [`Fault::Port`] or [`Fault::Form`];
/// nothing is stored then.
pub async fn compare(
    books: &mut Client,
    state: &mut Client,
    engine: &impl Engine,
) -> Result<Vec<Difference>, Fault> {
    // Not beside a replay: what is compared must not change under the comparison.
    let lock = "SELECT pg_try_advisory_lock($1)";
    let row = state.query_one(lock, &[&LOCK]).await.map_err(db)?;
    if !row.get::<_, bool>(0) {
        return Err(Fault::Busy);
    }
    let result = locked(books, state, engine).await;
    let unlock = "SELECT pg_advisory_unlock($1)";
    state.query_one(unlock, &[&LOCK]).await.map_err(db)?;
    result
}

async fn locked(
    books: &mut Client,
    state: &mut Client,
    engine: &impl Engine,
) -> Result<Vec<Difference>, Fault> {
    let all = differences(&expected(books, state).await?, &found(engine).await?);
    let subjects: Vec<&str> = all.iter().map(|d| d.subject.as_str()).collect();
    let wanted: Vec<&str> = all.iter().map(|d| d.expected.as_str()).collect();
    let held: Vec<&str> = all.iter().map(|d| d.found.as_str()).collect();
    let count = i64::try_from(all.len()).map_err(|_| Fault::Form)?;
    let tx = state.transaction().await.map_err(db)?;
    let insert = "INSERT INTO recovery.comparison (differences) VALUES ($1) RETURNING n";
    let n: i64 = tx.query_one(insert, &[&count]).await.map_err(db)?.get(0);
    let sql = "INSERT INTO recovery.difference \
               SELECT $1, s, e, f FROM unnest($2::text[], $3::text[], $4::text[]) AS t (s, e, f)";
    tx.execute(sql, &[&n, &subjects, &wanted, &held])
        .await
        .map_err(db)?;
    tx.commit().await.map_err(db)?;
    Ok(all)
}

/// Opens the cell.
///
/// # Errors
/// [`Fault::Closed`] unless the latest comparison found no difference and everything decided is
/// applied.
pub async fn open_cell(state: &Client) -> Result<(), Fault> {
    let sql = "INSERT INTO recovery.cell_open (comparison) \
               SELECT coalesce(max(n), 0) FROM recovery.comparison ON CONFLICT DO NOTHING";
    state.execute(sql, &[]).await.map_err(|_| Fault::Closed)?;
    Ok(())
}
