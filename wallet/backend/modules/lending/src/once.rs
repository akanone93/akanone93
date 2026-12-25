// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One answer for each key of a caller and an operation.

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;

use crate::fault::Fault;
use crate::queries::{KeepAnswer, TakeKey};

/// A change that was asked for under a key: either its first answer, or the right to make it.
#[derive(Clone)]
pub(crate) struct Once {
    caller: String,
    operation: &'static str,
    key: RowId,
    content: String,
}

/// The bytes of a UUID in its usual text form.
fn row(uuid: &str) -> Option<RowId> {
    let digits: String = uuid.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).ok()?;
    Some(RowId::new(number.to_be_bytes()))
}

impl Once {
    pub(crate) fn of<O: Declared>(
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<Self, Fault> {
        let principal = admitted.principal();
        let key = admitted.key().ok_or(Fault::invalid("key"))?;
        // The same key for another company is other content.
        let whom = principal.acting_for().map(|a| a.whom().as_str());
        Ok(Self {
            caller: format!("{}:{}", principal.caller().word(), principal.name()),
            operation: O::OPERATION.name,
            key: row(&key.to_string()).ok_or(Fault::invalid("key"))?,
            content: format!("{}\n{}", whom.unwrap_or_default(), request.write()),
        })
    }

    /// The first answer of this key, or nothing where the change is still to be made. Until
    /// the transaction ends, nobody else can use the key.
    pub(crate) async fn first<A: Wire>(&self, tx: &mut Tx<'_>) -> Result<Option<A>, Fault> {
        let params = (&*self.caller, self.operation, self.key, &*self.content);
        let (outcome, answer) = tx
            .optional::<TakeKey>(params)
            .await?
            .ok_or(Fault::Damaged)?;
        match (outcome.as_str(), answer) {
            ("NEW", None) => Ok(None),
            ("SAME", Some(answer)) => {
                let value = serde_json::from_str(&answer).map_err(|_| Fault::Damaged)?;
                let answer = A::accept(value).map_err(|_| Fault::Damaged)?;
                Ok(Some(answer))
            }
            ("KEY_REUSED", None) => Err(Fault::General(GeneralError::KeyReused)),
            _ => Err(Fault::Damaged),
        }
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
