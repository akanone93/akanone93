// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Migrations: numbered files that are applied once, in order, and never taken back.

use tokio_postgres::Row;
use tokio_postgres::types::ToSql;

use crate::cause::{Cause, open_cause};
use crate::session::Session;
use crate::{Context, DbError, sql_text};

const LOCK: &str = include_str!("../queries/lock_migrations.sql");
const COMPARE: &str = include_str!("../queries/compare_migrations.sql");
const RECORD: &str = include_str!("../queries/record_migration.sql");
const FINDINGS: &str = include_str!("../queries/findings.sql");

/// The migrations that every database needs before those of its modules.
pub const KIT_MIGRATIONS: &[Migration] = &[
    Migration::new(
        1,
        "0001_kit",
        include_str!("../../../migrations/0001_kit.sql"),
    ),
    Migration::new(
        2,
        "0002_requests",
        include_str!("../../../migrations/0002_requests.sql"),
    ),
    Migration::new(
        3,
        "0003_events",
        include_str!("../../../migrations/0003_events.sql"),
    ),
    Migration::new(
        4,
        "0004_jobs",
        include_str!("../../../migrations/0004_jobs.sql"),
    ),
    Migration::new(
        5,
        "0005_proofs",
        include_str!("../../../migrations/0005_proofs.sql"),
    ),
];

/// One file of changes to the schema.
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    number: i32,
    name: &'static str,
    sql: &'static str,
}

impl Migration {
    /// The migration with this number, file name without ending, and content.
    #[must_use]
    pub const fn new(number: i32, name: &'static str, sql: &'static str) -> Self {
        Self { number, name, sql }
    }

    /// Its number, by which the migrations of all modules are ordered.
    #[must_use]
    pub const fn number(&self) -> i32 {
        self.number
    }

    fn refused(self, finding: impl Into<String>) -> DbError {
        DbError::Migration {
            number: self.number,
            finding: finding.into(),
        }
    }
}

impl Context {
    /// Applies the migrations that this database does not have yet, each in one transaction
    /// with its cause, and returns how many there were. Needs the sign-in of the owner.
    ///
    /// Refuses, without a change: an applied file that is unknown here or was edited, a file
    /// that comes after a later one, one that would end its own transaction, and one that leaves
    /// a table that can be changed without a cause or a role with too many rights.
    ///
    /// # Errors
    /// `Migration` for each of these refusals, and every `DbError` of the connection.
    pub async fn migrate(&mut self, migrations: &[Migration]) -> Result<usize, DbError> {
        let mut applied: usize = 0;
        while self.migrate_next(migrations).await? {
            applied = applied.saturating_add(1);
        }
        Ok(applied)
    }

    async fn migrate_next(&mut self, migrations: &[Migration]) -> Result<bool, DbError> {
        let deadline = self.deadline;
        let session = self.begin(false).await?;
        let Some(next) = deadline.limit(next(&session, migrations)).await?? else {
            session.roll_back(deadline).await;
            return Ok(false);
        };
        let cause = deadline.limit(self.apply(&session, next)).await??;
        session.complete(deadline, cause).await?;
        Ok(true)
    }

    async fn apply(&self, session: &Session, next: Next) -> Result<crate::RowId, DbError> {
        let migration = next.migration;
        if sql_text::ends_transaction(migration.sql) {
            return Err(migration.refused("would end its own transaction"));
        }
        let cause = Cause::operation("kit.Migrate");
        let mut opened = None;
        if next.has_causes {
            opened = Some(open_cause(session, &self.database, &self.request, &cause).await?);
        }
        let client = session.raw()?;
        client.batch_execute(migration.sql).await.map_err(|error| {
            let code = error.code().map_or("none", |code| code.code()).to_owned();
            migration.refused(format!("code {code}"))
        })?;
        let opened = match opened {
            Some(id) => id,
            None => open_cause(session, &self.database, &self.request, &cause).await?,
        };
        let findings = client.query(FINDINGS, &[]).await?;
        if !findings.is_empty() {
            let texts: Result<Vec<String>, _> = findings.iter().map(|row| row.try_get(0)).collect();
            return Err(migration.refused(texts?.join("; ")));
        }
        let values: [&(dyn ToSql + Sync); 3] = [&migration.number, &migration.name, &migration.sql];
        client.execute(RECORD, &values).await?;
        Ok(opened)
    }
}

struct Next {
    migration: Migration,
    has_causes: bool,
}

/// Finds the first migration that is missing, after everything applied was compared.
async fn next(session: &Session, migrations: &[Migration]) -> Result<Option<Next>, DbError> {
    let lock = session.raw()?.query_one(LOCK, &[]).await?;
    let has_causes: bool = lock.try_get(1)?;
    if !has_causes {
        let migration = migrations.first().copied();
        return Ok(migration.map(|migration| Next {
            migration,
            has_causes,
        }));
    }
    let numbers: Vec<i32> = migrations.iter().map(|m| m.number).collect();
    let names: Vec<&str> = migrations.iter().map(|m| m.name).collect();
    let texts: Vec<&str> = migrations.iter().map(|m| m.sql).collect();
    let values: [&(dyn ToSql + Sync); 3] = [&numbers, &names, &texts];
    let rows = session.raw()?.query(COMPARE, &values).await?;
    let missing = first_missing(&rows)?;
    let migration = migrations
        .iter()
        .find(|m| Some(m.number) == missing)
        .copied();
    Ok(migration.map(|migration| Next {
        migration,
        has_causes,
    }))
}

fn first_missing(rows: &[Row]) -> Result<Option<i32>, DbError> {
    let mut missing = None;
    for row in rows {
        let (number, applied, same): (i32, bool, bool) =
            (row.try_get(0)?, row.try_get(1)?, row.try_get(2)?);
        if applied && !same {
            let finding = "the applied file is unknown here or differs".to_owned();
            return Err(DbError::Migration { number, finding });
        }
        if applied && let Some(number) = missing {
            let finding = "comes after a later one that is applied".to_owned();
            return Err(DbError::Migration { number, finding });
        }
        if !applied && missing.is_none() {
            missing = Some(number);
        }
    }
    Ok(missing)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: ARC-020.
    #[test]
    fn the_migrations_of_the_kit_start_at_one_and_carry_the_name_of_their_file() {
        for (place, migration) in (1..).zip(KIT_MIGRATIONS) {
            assert_eq!(migration.number, place);
            assert!(migration.name.starts_with(&format!("{place:04}_")));
        }
    }
}
