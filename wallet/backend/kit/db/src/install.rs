// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The set-up of a database before any module can act in it: the role of the owner, the database
//! itself, and the first rows. Every text is fixed when the program is built and every value is
//! bound; only the name of a new database, which cannot be bound, is written into its statement
//! and is refused unless it is a plain word. A program of a part has no right to any of it.

use tokio_postgres::types::ToSql;
use tokio_postgres::{Client, Config, NoTls};

use crate::DbError;

/// One fixed text with its bound values.
#[derive(Clone, Copy, Debug)]
pub struct Statement<'a> {
    /// The text of the program.
    pub text: &'static str,
    /// The values, in the order of their numbers.
    pub values: &'a [&'a (dyn ToSql + Sync)],
}

/// Runs `work` on one connection that ends with it.
async fn connected<T>(
    config: Config,
    work: impl AsyncFnOnce(&Client) -> Result<T, DbError>,
) -> Result<T, DbError> {
    let (client, connection) = config
        .connect(NoTls)
        .await
        .map_err(|_| DbError::Unavailable)?;
    let work = async move {
        let done = work(&client).await;
        drop(client);
        done
    };
    tokio::join!(work, connection).0
}

/// Whether the name can stand in a statement as it is.
fn is_plain(name: &str) -> bool {
    let mut signs = name.bytes();
    signs.next().is_some_and(|first| first.is_ascii_lowercase())
        && signs.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        && name.len() <= 63
}

/// Whether the database is there now and belongs to the owner.
async fn created(client: &Client, owner: &'static str, name: &str) -> Result<bool, DbError> {
    // The roles of the modules belong to the whole server. Held until the connection ends.
    let lock = "SELECT pg_advisory_lock(hashtextextended('kit.install', 0))";
    client.batch_execute(lock).await?;
    let role = "SELECT FROM pg_roles WHERE rolname = 'wallet_owner'";
    if client.query_opt(role, &[]).await?.is_none() {
        client.batch_execute(owner).await?;
    }
    let of = "SELECT pg_get_userbyid(datdba) = 'wallet_owner' FROM pg_database WHERE datname = $1";
    if let Some(row) = client.query_opt(of, &[&name]).await? {
        return Ok(row.try_get(0)?);
    }
    let create = format!("CREATE DATABASE {name} TEMPLATE template0 OWNER wallet_owner");
    client.batch_execute(&create).await?;
    Ok(true)
}

/// Creates the role `wallet_owner` with the statements `owner` and the database where they are
/// missing, and does `work` while no other set-up runs on this server. `config` is the
/// connection of an administrator. Answers nothing, and does no work, if a database with this
/// name belongs to somebody else.
///
/// # Errors
/// `NotAllowed` for a name that is no plain word; every `DbError` of the connection.
pub async fn database<T>(
    config: Config,
    owner: &'static str,
    name: &str,
    work: impl AsyncFnOnce() -> T,
) -> Result<Option<T>, DbError> {
    if !is_plain(name) {
        return Err(DbError::NotAllowed);
    }
    connected(config, async |client| {
        if created(client, owner, name).await? {
            Ok(Some(work().await))
        } else {
            Ok(None)
        }
    })
    .await
}

/// Creates the database for `work` and removes it after it. One with this name that is there is
/// removed first, if it belongs to the owner and `spare` allows it; otherwise nothing happens
/// and nothing is answered. If `work` fails, its database stays. No other set-up runs on this
/// server meanwhile.
///
/// # Errors
/// `NotAllowed` for a name that is no plain word; every `DbError` of the connection.
pub async fn passing<T, E>(
    config: Config,
    owner: &'static str,
    name: &str,
    spare: impl AsyncFnOnce() -> bool,
    work: impl AsyncFnOnce() -> Result<T, E>,
) -> Result<Option<Result<T, E>>, DbError> {
    if !is_plain(name) {
        return Err(DbError::NotAllowed);
    }
    connected(config, async |client| {
        if !created(client, owner, name).await? || !spare().await {
            return Ok(None);
        }
        let remove = format!("DROP DATABASE {name} WITH (FORCE)");
        client.batch_execute(&remove).await?;
        created(client, owner, name).await?;
        let done = work().await;
        if done.is_ok() {
            client.batch_execute(&remove).await?;
        }
        Ok(Some(done))
    })
    .await
}

/// The names that one fixed question answers, one text in each row.
///
/// # Errors
/// Every `DbError` of the connection and the question.
pub async fn names(config: Config, question: &'static str) -> Result<Vec<String>, DbError> {
    connected(config, async |client| {
        let rows = client.query(question, &[]).await?;
        rows.iter().map(|row| Ok(row.try_get(0)?)).collect()
    })
    .await
}

/// As [`names`], for a question with bound values, read only.
///
/// # Errors
/// Every `DbError` of the connection and the question.
pub async fn listed(config: Config, asked: Statement<'_>) -> Result<Vec<String>, DbError> {
    connected(config, async |client| {
        client.batch_execute("BEGIN READ ONLY").await?;
        let rows = client.query(asked.text, asked.values).await?;
        rows.iter().map(|row| Ok(row.try_get(0)?)).collect()
    })
    .await
}

/// Runs the statements in one transaction that begins with `begin`, which opens its cause. It is
/// completed if `holds` answers one row with `true`, and otherwise nothing has changed.
///
/// # Errors
/// Every `DbError` of the statements; then nothing has changed either.
pub async fn change(
    config: Config,
    begin: &'static str,
    statements: &[Statement<'_>],
    holds: Statement<'_>,
) -> Result<bool, DbError> {
    connected(config, async |client| {
        client.batch_execute(begin).await?;
        for one in statements {
            client.query(one.text, one.values).await?;
        }
        let row = client.query_one(holds.text, holds.values).await?;
        let kept = row.try_get(0)?;
        let end = if kept { "COMMIT" } else { "ROLLBACK" };
        client.batch_execute(end).await?;
        Ok(kept)
    })
    .await
}
