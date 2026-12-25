// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One answer for each key of a caller and an operation.

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundaries, Boundary, Moment};

use crate::fault::Fault;
use crate::queries::{KeepAnswer, StartKey, TakeKey};

/// A change asked for under a key: either its first answer, or the right to make it.
pub(crate) struct Once {
    caller: String,
    operation: &'static str,
    key: RowId,
    content: String,
}

/// The bytes of a UUID in its usual text form.
pub(crate) fn row(uuid: &str) -> Option<RowId> {
    let digits: String = uuid.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).ok()?;
    Some(RowId::new(number.to_be_bytes()))
}

/// The text form of the bytes of a UUID.
pub(crate) fn uuid(row: RowId) -> String {
    let n = u128::from_be_bytes(*row.as_bytes());
    let hex = format!("{n:032x}");
    let part = |from: usize, to: usize| hex.get(from..to).unwrap_or_default().to_owned();
    [
        part(0, 8),
        part(8, 12),
        part(12, 16),
        part(16, 20),
        part(20, 32),
    ]
    .join("-")
}

/// The first answer of this key, asked before work that goes on outside a transaction. The
/// transaction of the change asks again, so that there is one effect.
pub(crate) async fn first_answer<A: Wire + Send>(
    bounds: &Boundaries,
    ctx: &mut Context,
    once: &Once,
    operation: &'static str,
) -> Result<Option<A>, Fault> {
    bounds.step_boundary(Boundary::new(
        "risk.once",
        "first_answer 1",
        Moment::BeforeChange,
    ));
    ctx.transaction_boxed(Cause::operation(operation), |tx| {
        Box::pin(async move { once.first(tx).await })
    })
    .await
}

impl Once {
    pub(crate) fn of<O: Declared>(
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<Self, Fault> {
        let principal = admitted.principal();
        let key = admitted.key().and_then(|key| row(key.as_str()));
        Ok(Self {
            caller: format!("{}:{}", principal.caller().word(), principal.name()),
            operation: O::OPERATION.name,
            key: key.ok_or(Fault::invalid("idempotency_key"))?,
            content: request.write().to_string(),
        })
    }

    /// The first answer of this key, or nothing where the change is still to be made. Until
    /// the transaction ends, nobody else can use the key.
    pub(crate) async fn first<A: Wire>(&self, tx: &mut Tx<'_>) -> Result<Option<A>, Fault> {
        let params = (&*self.caller, self.operation, self.key, &*self.content);
        let found = tx
            .optional::<TakeKey>(params)
            .await?
            .ok_or(Fault::Damaged)?;
        match (found.0.as_str(), found.1) {
            ("NEW", None) => Ok(None),
            ("SAME", Some(answer)) => {
                let value = serde_json::from_str(&answer).map_err(|_| Fault::Damaged)?;
                A::accept(value).map(Some).map_err(|_| Fault::Damaged)
            }
            ("KEY_REUSED", None) => Err(Fault::General(GeneralError::KeyReused)),
            _ => Err(Fault::Damaged),
        }
    }

    /// Holds the key for this content before the first effect of a change that also has steps
    /// outside the database. The same content may start again.
    pub(crate) async fn start(&self, tx: &mut Tx<'_>) -> Result<(), Fault> {
        let params = (&*self.caller, self.operation, self.key, &*self.content);
        let (held,) = tx
            .optional::<StartKey>(params)
            .await?
            .ok_or(Fault::Damaged)?;
        held.then_some(())
            .ok_or(Fault::General(GeneralError::KeyReused))
    }

    pub(crate) async fn keep(&self, tx: &mut Tx<'_>, answer: &impl Wire) -> Result<(), Fault> {
        let answer = answer.write().to_string();
        let params = (
            &*self.caller,
            self.operation,
            self.key,
            &*self.content,
            &*answer,
        );
        tx.run::<KeepAnswer>(params).await?;
        Ok(())
    }
}
