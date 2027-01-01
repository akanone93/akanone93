// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The few statements that no module can make: the role of the owner, the database, the row that
//! names the cell and the bounds of the records. Everything else goes through the modules.

use kit_db::install::{self, Statement};
use kit_db::types::ToSql;
use kit_db::{Config, DbError};

use crate::Fault;
use crate::plan::{New, Plan};

const OWNER: &str = include_str!("../../../migrations/bootstrap.sql");
/// How many records and signals of one module may wait for the watch, the first values of
/// `watch.recordsWaiting` and `watch.signalsWaiting`.
const WAITING: (i64, i64) = (1_000_000, 2_000_000);

/// The connection of a role to the database of the plan.
pub(crate) fn config(plan: &Plan, user: &str, database: &str) -> Config {
    let mut config = Config::new();
    config
        .host(plan.address.ip().to_string())
        .port(plan.address.port())
        .user(user)
        .dbname(database);
    config
}

/// Creates the role of the owner and the database where they are missing, and does `work` while
/// no other call sets up a cell on this server. A database with this name that somebody else owns
/// is refused, not taken over.
pub(crate) async fn alone<T>(
    plan: &Plan,
    new: &New,
    work: impl AsyncFnOnce() -> Result<T, Fault>,
) -> Result<T, Fault> {
    let config = config(plan, &new.administrator, "postgres");
    match install::database(config, OWNER, &plan.database, work).await {
        Ok(Some(done)) => done,
        Ok(None) => Err(Fault::Server("a database with this name is not of a cell")),
        Err(DbError::Unavailable) => Err(Fault::Server("it does not answer")),
        Err(_) => Err(Fault::Server("the database cannot be created")),
    }
}

/// Every change has a cause, also this one.
const BEGIN: &str = "BEGIN; SELECT pg_advisory_xact_lock(hashtextextended('walletctl', 0)); \
    SELECT kit.open_cause('walletctl', sha256('walletctl'), 'config.CreateCell', \
    '\\x00000000000000000000000000000001', sha256('cell create'), 'release-line', NULL, NULL)";
const NAME: &str = "INSERT INTO config.cell (institution, environment) SELECT $1, $2 \
    WHERE NOT EXISTS (SELECT FROM config.cell)";
const LIMITS: &str = "SELECT kit.set_record_limit(m.name, $1, $2) FROM kit.modules AS m";
const SAME: &str = "SELECT institution = $1 AND environment = $2 \
    AND NOT EXISTS (SELECT FROM config.release) FROM config.cell";

const FINISHED: &str = "SELECT EXISTS (SELECT FROM config.release WHERE state = 'active') \
    AND EXISTS (SELECT FROM config.cell)";

/// Whether the database of the plan holds a finished cell. Nothing is changed.
pub(crate) async fn is_finished(plan: &Plan) -> Result<bool, Fault> {
    let config = config(plan, "wallet_owner", &plan.database);
    let asked = Statement {
        text: FINISHED,
        values: &[],
    };
    let found = install::change(config, "BEGIN READ ONLY", &[], asked).await;
    found.map_err(|_| Fault::Server("it holds no cell, or does not answer"))
}

/// Names the cell once and sets the bounds of the records of every module that has none. A
/// database that names another cell, or whose cell is finished, is refused without a change.
pub(crate) async fn name_cell(plan: &Plan, new: &New) -> Result<(), Fault> {
    let config = config(plan, &new.administrator, &plan.database);
    let names: [&(dyn ToSql + Sync); 2] = [&new.cell.institution, &new.cell.environment];
    let statement = |text, values| Statement { text, values };
    let steps = [
        statement(NAME, &names),
        statement(LIMITS, &[&WAITING.0, &WAITING.1]),
    ];
    match install::change(config, BEGIN, &steps, statement(SAME, &names)).await {
        Ok(true) => Ok(()),
        Ok(false) => Err(Fault::Exists),
        Err(_) => Err(Fault::Server("the cell cannot be named")),
    }
}
