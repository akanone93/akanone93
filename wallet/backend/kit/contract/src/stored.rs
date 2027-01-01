// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the door over the database needs from the program that serves a module. A change and
//! the record of its call become final in one transaction; before an operation that acts, the
//! record is final already, so that nothing is done that no record holds.

use core::future::Future;
use core::pin::Pin;
use std::time::Duration;

use kit_db::{Cause, Context, DbError, Tx, Work};
use kit_errors::{Failure, GeneralError};
pub use kit_flow::{Boundaries, Boundary, Moment};

use crate::{Body, Call, Halted, Operation};

/// When a caller may ask again after a result that is not known or a busy database.
const AGAIN: Duration = Duration::from_secs(1);

/// What a program lends a door for one call.
pub trait Host: Send + Sync {
    /// The door to the database for this call; nothing if it cannot be made.
    fn context(&self) -> Option<Context>;

    /// The step boundaries of the program.
    fn boundaries(&self) -> &Boundaries;

    /// Writes into the transaction of a change what belongs to the call: the use of its pass
    /// and its record. It is the last statement of the transaction.
    fn record<'a>(
        &'a self,
        tx: &'a mut Tx<'_>,
        call: &'a Call,
        operation: &'static Operation,
    ) -> impl Future<Output = Result<(), Undone>> + Send + 'a;
}

/// Why a transaction of a door was taken back.
#[derive(Debug)]
pub enum Undone {
    /// The module or the request layer has refused.
    Halted(Halted),
    /// The database did not do it.
    Database(DbError),
}

impl From<DbError> for Undone {
    fn from(error: DbError) -> Self {
        Self::Database(error)
    }
}

impl From<Halted> for Undone {
    fn from(halted: Halted) -> Self {
        Self::Halted(halted)
    }
}

impl Undone {
    /// What the caller gets. Nothing of the database but its class reaches the caller. After a
    /// result that is not known the caller is told to ask again with the same key.
    #[must_use]
    pub fn halted(self) -> Halted {
        let error = match self {
            Self::Halted(halted) => return halted,
            Self::Database(error) => error,
        };
        let general = match error {
            DbError::OutcomeUnknown { .. } => Some(GeneralError::StillRunning { after: AGAIN }),
            ref other => other.general(),
        };
        general.map_or_else(|| Failure::internal(error).into(), Halted::from)
    }
}

/// The context of the call.
///
/// # Errors
/// `WLT-0010` without one.
pub fn context<H: Host>(host: &H) -> Result<Context, Halted> {
    let unavailable = GeneralError::DependencyUnavailable { after: AGAIN };
    host.context().ok_or_else(|| unavailable.into())
}

/// Makes the work of one operation on the heap, in a step of its own. Without it every request
/// would need the stack for all operations of its module at once, and a large module would
/// end its program with the first request.
#[inline(never)]
pub fn apart<F>(work: impl FnOnce() -> F) -> Pin<Box<F>>
where
    F: Future<Output = Result<Body, Halted>>,
{
    Box::pin(work())
}

/// The cause of the change that an operation makes.
#[must_use]
pub fn cause(operation: &'static Operation) -> Cause {
    Cause::operation(operation.stored_name())
}

/// Makes the record of a call that acts final, before it acts.
///
/// # Errors
/// What [`Host::record`] refuses and what the database says; nothing was done then.
pub async fn note<H: Host>(
    context: &mut Context,
    host: &H,
    call: &Call,
    operation: &'static Operation,
) -> Result<(), Halted> {
    host.boundaries().step_boundary(Boundary::new(
        operation.full_name,
        "record",
        Moment::BeforeChange,
    ));
    let done: Result<(), Undone> = context
        .transaction_boxed(cause(operation), move |tx| {
            Box::pin(host.record(tx, call, operation))
        })
        .await;
    done.map_err(Undone::halted)
}

/// Runs the one transaction of an operation that writes. The work makes the change, writes the
/// record and gives the answer; it is run again if the database asks for it.
///
/// # Errors
/// What the work refuses and what the database says; nothing was changed then, unless the
/// caller is told to ask again.
pub async fn write<'env, F>(
    context: &mut Context,
    boundaries: &Boundaries,
    operation: &'static Operation,
    work: F,
) -> Result<Body, Halted>
where
    F: for<'t> FnMut(&'t mut Tx<'env>) -> Work<'t, Body, Undone> + Send,
{
    boundaries.step_boundary(Boundary::new(
        operation.full_name,
        "commit",
        Moment::BeforeChange,
    ));
    let done = context.transaction_boxed(cause(operation), work).await;
    done.map_err(Undone::halted)
}

#[cfg(test)]
mod tests {
    use crate::shared::{closure, queue, wallet_use};

    // Verifies: ARC-020.
    #[test]
    fn the_database_takes_the_cause_of_every_shared_change() {
        let all = [
            closure::OPERATIONS,
            queue::OPERATIONS,
            wallet_use::OPERATIONS,
        ];
        let changes = all.into_iter().flatten().filter(|one| one.changes());
        for operation in changes {
            let name = super::cause(operation);
            let begins = format!("{name:?}").contains("op: \"closure.")
                || format!("{name:?}").contains("op: \"queue.");
            assert!(begins, "{name:?}");
        }
    }
}
