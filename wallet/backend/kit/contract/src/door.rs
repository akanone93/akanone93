// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! An interface that is called by name with JSON.

use core::future::Future;

use serde_json::Value;

use crate::{Call, ContractError, Operation, Refusal, Refused, Wire};

/// All operations of one module, called by name. The suites know an implementation only as a
/// door, so that a program behind a network passes the same checks as a fake.
pub trait Door: Send + Sync {
    /// The declarations of the operations.
    fn operations(&self) -> &'static [Operation];

    /// Carries out one operation. Refuses an unknown name, a caller that the declaration does
    /// not name, a change without a key and a field that the request does not know, before the
    /// module is asked.
    fn call(
        &self,
        call: &Call,
        operation: &str,
        request: Value,
    ) -> impl Future<Output = Result<Value, Refused>> + Send;
}

/// Reads a request, asks the module and writes its answer.
///
/// # Errors
/// `WLT-0002` for a request that cannot be read, or the refusal of the module.
pub async fn through<Q, A, E, F>(request: Value, ask: impl FnOnce(Q) -> F) -> Result<Value, Refused>
where
    Q: Wire,
    A: Wire,
    E: ContractError,
    F: Future<Output = Result<A, Refusal<E>>>,
{
    let answer = ask(Q::read(request)?).await?;
    Ok(answer.write())
}
