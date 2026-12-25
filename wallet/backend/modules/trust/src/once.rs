// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One answer for each key of a caller and an operation.

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{Context, RowId, Tx};
use kit_errors::GeneralError;

use crate::fault::Fault;
use crate::queries::{KeepAnswer, LiftBegun, NoteLiftBegun, ReleaseKey, TakeKey};
use crate::secrets::Keys;

/// A change that was asked for under a key.
#[derive(Clone)]
pub(crate) struct Once {
    caller: String,
    operation: &'static str,
    key: RowId,
    content: Vec<u8>,
}

impl Once {
    /// `whom` separates callers without a sign-in: the party or the source that was found.
    pub(crate) fn of<O: Declared>(
        keys: &Keys,
        admitted: &Admitted<O>,
        request: &O::Request,
        whom: &str,
    ) -> Result<Self, Fault> {
        let principal = admitted.principal();
        let key = admitted.key().ok_or(Fault::invalid("key"))?;
        let digits: String = key.as_str().chars().filter(|c| *c != '-').collect();
        let key = u128::from_str_radix(&digits, 16).map_err(|_| Fault::invalid("key"))?;
        Ok(Self {
            caller: format!("{}:{}:{whom}", principal.caller().word(), principal.name()),
            operation: O::OPERATION.name,
            key: RowId::new(key.to_be_bytes()),
            content: keys.mac("request", &[request.write().to_string().as_bytes()]),
        })
    }

    /// The request in one word, under which what it made is found again after a stop.
    pub(crate) fn name(&self) -> String {
        let key = u128::from_be_bytes(*self.key.as_bytes());
        format!("{}|{}|{key:032x}", self.caller, self.operation)
    }

    /// The first answer of this key, or nothing where the change is still to be made.
    pub(crate) async fn first<A: Wire>(&self, tx: &mut Tx<'_>) -> Result<Option<A>, Fault> {
        let params = (&*self.caller, self.operation, self.key, &*self.content);
        let (outcome, answer) = tx
            .optional::<TakeKey>(params)
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        match (outcome.as_str(), answer) {
            ("NEW", None) => Ok(None),
            ("SAME", Some(plain)) => {
                let value = serde_json::from_slice(&plain).map_err(|_| Fault::Damaged("answer"))?;
                A::accept(value)
                    .map(Some)
                    .map_err(|_| Fault::Damaged("answer"))
            }
            ("KEY_REUSED", None) => Err(Fault::General(GeneralError::KeyReused)),
            ("RUNNING", None) => Err(Fault::General(GeneralError::StillRunning {
                after: core::time::Duration::from_secs(5),
            })),
            _ => Err(Fault::Damaged("outcome")),
        }
    }

    /// Notes, in the transaction that begins it, that this request has begun a lift.
    pub(crate) async fn begins_lift(&self, tx: &mut Tx<'_>) -> Result<(), Fault> {
        let params = (&*self.caller, self.operation, self.key);
        tx.run::<NoteLiftBegun>(params).await?;
        Ok(())
    }

    /// Whether an earlier run of this request began a lift: it begins no second one.
    pub(crate) async fn has_begun_lift(&self, ctx: &mut Context) -> Result<bool, Fault> {
        ctx.read_boxed(|rx| {
            Box::pin(async move {
                let params = (&*self.caller, self.operation, self.key);
                let found = rx.optional::<LiftBegun>(params).await?;
                Ok::<_, Fault>(found.is_some_and(|row| row.0))
            })
        })
        .await
    }

    pub(crate) async fn keep(&self, tx: &mut Tx<'_>, answer: &impl Wire) -> Result<(), Fault> {
        let plain = answer.write().to_string();
        let params = (&*self.caller, self.operation, self.key, plain.as_bytes());
        tx.run::<KeepAnswer>(params).await?;
        Ok(())
    }

    /// Lets the same key be used again at once: the change is made, but no answer was given.
    pub(crate) async fn release(&self, tx: &mut Tx<'_>) -> Result<(), Fault> {
        let params = (&*self.caller, self.operation, self.key);
        tx.run::<ReleaseKey>(params).await?;
        Ok(())
    }
}
