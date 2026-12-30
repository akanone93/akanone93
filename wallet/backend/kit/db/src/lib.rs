// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The only way to the database: queries that are fixed when the program is built, one role for
//! each module, transactions that need a cause, and migrations.
//!
//! A call to another part takes the [`Context`]. A transaction borrows it, so such a call cannot
//! be written inside:
//!
//! ```compile_fail,E0502
//! # use kit_db::{Cause, Context, DbError};
//! async fn ask_another_part(_: &Context) {}
//!
//! async fn wrong(ctx: &mut Context) -> Result<(), DbError> {
//!     ctx.transaction(Cause::operation("sample.Change"), async |_tx| {
//!         ask_another_part(ctx).await;
//!         Ok(())
//!     })
//!     .await
//! }
//! ```
//!
//! Before and after it is allowed:
//!
//! ```
//! # use kit_db::{Cause, Context, DbError};
//! async fn ask_another_part(_: &Context) {}
//!
//! async fn right(ctx: &mut Context) -> Result<(), DbError> {
//!     ask_another_part(ctx).await;
//!     let result =
//!         ctx.transaction(Cause::operation("sample.Change"), async |_tx| Ok(())).await;
//!     ask_another_part(ctx).await;
//!     result
//! }
//! ```

mod cause;
mod check;
mod context;
mod database;
mod deadline;
mod error;
pub mod install;
mod key;
mod migrate;
mod order;
mod pace;
mod proofs;
mod query;
mod repeats;
mod session;
mod shared;
mod sql_text;
mod transaction;
mod value;

pub use cause::{Cause, ProofClass};
pub use check::{Checked, check_queries, unused_files};
pub use context::{Context, Principal, Request, Rx, Work};
pub use database::{Database, Limits, Program};
pub use deadline::Deadline;
pub use error::{Constraint, DbError};
pub use key::IdempotencyKey;
pub use migrate::{KIT_MIGRATIONS, Migration};
pub use order::LOCK_ORDER;
pub use pace::{Pace, Reason};
pub use query::{FromRow, Kind, Module, Params, Query};
pub use repeats::{Answer, Intention, Once, Refusal, shared_checks};
pub use shared::Owner;
#[doc(hidden)]
pub use shared::SharedText;
pub use tokio_postgres::{Config, NoTls, config, types};
pub use transaction::{FirstStep, Tx, Unless};
pub use value::{At, Digest, RowId, Trace};

/// Answers of the server as text, for the test database only.
#[cfg(feature = "testing")]
pub mod testing {
    pub use tokio_postgres::{Error, SimpleQueryMessage};
}
