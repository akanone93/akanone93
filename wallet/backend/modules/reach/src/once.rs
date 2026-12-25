// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One answer for each key of a caller and an operation.

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;

use crate::fault::Fault;
use crate::queries::{KeepAnswer, TakeKey};

/// A change that was asked for under a key.
pub(crate) struct Once {
    caller: String,
    operation: &'static str,
    key: RowId,
    content: String,
}

/// The name under which the answers of a caller are kept.
pub(crate) fn caller_name(word: &str, name: &str) -> String {
    format!("{word}:{name}")
}

impl Once {
    fn of<O: Declared>(admitted: &Admitted<O>, request: &O::Request) -> Result<Self, Fault> {
        let principal = admitted.principal();
        let key = admitted.key().ok_or(Fault::invalid("key"))?;
        let digits: String = key.as_str().chars().filter(|c| *c != '-').collect();
        let key = u128::from_str_radix(&digits, 16).map_err(|_| Fault::invalid("key"))?;
        Ok(Self {
            caller: caller_name(principal.caller().word(), &principal.name()),
            operation: O::OPERATION.name,
            key: RowId::new(key.to_be_bytes()),
            content: request.write().to_string(),
        })
    }

    /// The first answer of this key, or the right to make the change. Until the transaction
    /// ends, nobody else can use the key.
    pub(crate) async fn take<O: Declared>(
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<(Self, Option<O::Answer>), Fault> {
        let once = Self::of(admitted, request)?;
        let params = (&*once.caller, once.operation, once.key, &*once.content);
        let (outcome, answer) = tx
            .optional::<TakeKey>(params)
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        match (outcome.as_str(), answer) {
            ("NEW", None) => Ok((once, None)),
            ("SAME", Some(kept)) => {
                let value = serde_json::from_str(&kept).map_err(|_| Fault::Damaged("answer"))?;
                let answer = O::Answer::accept(value).map_err(|_| Fault::Damaged("answer"))?;
                Ok((once, Some(answer)))
            }
            ("KEY_REUSED", None) => Err(GeneralError::KeyReused.into()),
            _ => Err(Fault::Damaged("outcome")),
        }
    }

    /// Keeps the answer in the transaction of the change.
    pub(crate) async fn keep(&self, tx: &mut Tx<'_>, answer: &impl Wire) -> Result<(), Fault> {
        let answer = answer.write().to_string();
        let params = (
            &*self.caller,
            self.operation,
            self.key,
            &*self.content,
            &*answer,
        );
        tx.optional::<KeepAnswer>(params).await?;
        Ok(())
    }
}
