// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The check of queries against the migrated database, called by a test of each module.

use std::path::Path;

use tokio_postgres::types::Type;

use crate::session::Session;
use crate::{Context, DbError, FromRow, Kind, Module, Params, Query, sql_text};

/// A query in the list of its module. Made only by [`queries!`](crate::queries).
#[derive(Debug, Clone, Copy)]
pub struct Checked {
    name: &'static str,
    file: &'static str,
    module: Module,
    kind: Kind,
    sql: &'static str,
    plan: &'static str,
    params_fit: fn(&[Type]) -> bool,
    row_fits: fn(&[Type]) -> bool,
}

impl Checked {
    /// The entry of this query.
    #[must_use]
    pub const fn of<Q: Query>() -> Self {
        Self {
            name: Q::NAME,
            file: Q::FILE,
            module: Q::MODULE,
            kind: Q::KIND,
            sql: Q::SQL,
            plan: Q::PLAN,
            params_fit: <Q::Params<'static>>::accepts,
            row_fits: Q::Row::accepts,
        }
    }

    fn role(self) -> &'static str {
        match self.kind {
            Kind::Read => self.module.read_role(),
            Kind::Write | Kind::Lock(_) => self.module.write_role(),
        }
    }
}

/// Compares queries with the database, as the role that will run them, without running one.
/// Finds a wrong name, a wrong type of a parameter or column, a missing right, also on the
/// schema of another module, and text that the rules forbid. An empty list means none.
///
/// # Errors
/// Every `DbError` of the connection.
pub async fn check_queries(
    context: &mut Context,
    queries: &[Checked],
) -> Result<Vec<String>, DbError> {
    let mut findings = Vec::new();
    for query in queries {
        for rule in sql_text::query_findings(query.kind, query.sql) {
            findings.push(format!("{}: {rule}", query.name));
        }
        if let Some(finding) = check_on_server(context, *query).await? {
            findings.push(format!("{}: {finding}", query.name));
        }
    }
    Ok(findings)
}

async fn check_on_server(context: &mut Context, query: Checked) -> Result<Option<String>, DbError> {
    let deadline = context.deadline;
    let mut lease = context.database.lease(deadline).await?;
    let mut session =
        Session::begin(lease.client()?, true, context.database.limits(), deadline).await?;
    session.take_role(query.role()).await?;
    let tx = session.raw();
    let finding = match tx.prepare(query.sql).await {
        Err(error) => Some(answer(&error)),
        Ok(statement) => {
            let columns: Vec<Type> = statement
                .columns()
                .iter()
                .map(|column| column.type_().clone())
                .collect();
            if !(query.params_fit)(statement.params()) {
                Some(format!("parameters are {:?}", statement.params()))
            } else if !(query.row_fits)(&columns) {
                Some(format!("columns are {columns:?}"))
            } else {
                tx.batch_execute(query.plan)
                    .await
                    .err()
                    .map(|error| answer(&error))
            }
        }
    };
    session.roll_back(deadline).await?;
    lease.give_back();
    Ok(finding)
}

/// The answer of the server to a query without values, so it names only parts of the schema.
fn answer(error: &tokio_postgres::Error) -> String {
    error
        .as_db_error()
        .map_or_else(|| "no answer".to_owned(), |e| e.message().to_owned())
}

/// The files in this folder that no query uses, relative to the folder of the crate. A file
/// that nobody declares is never checked, so a test of each module expects an empty list.
///
/// # Errors
/// The error of the file system.
pub fn unused_files(
    crate_folder: &Path,
    folder: &str,
    queries: &[Checked],
) -> std::io::Result<Vec<String>> {
    let mut unused = Vec::new();
    for entry in std::fs::read_dir(crate_folder.join(folder))? {
        let file = format!("{folder}/{}", entry?.file_name().to_string_lossy());
        if !queries.iter().any(|query| query.file == file) {
            unused.push(file);
        }
    }
    unused.sort();
    Ok(unused)
}
