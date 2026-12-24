// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One answer for each key of a caller and an operation.

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{RowId, Tx};

use crate::queries::{KeepAnswer, TakeKey};
use crate::{Fault, Ledger};

/// A change that was asked for under a key: either its first answer, or the right to make it.
pub(crate) struct Once {
    caller: String,
    operation: &'static str,
    key: RowId,
    content: String,
}

impl Once {
    pub(crate) fn of<O: Declared>(
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<Self, Fault> {
        let principal = admitted.principal();
        let key = admitted.key().ok_or(Fault::invalid("key"))?;
        Ok(Self {
            caller: format!("{}:{}", principal.caller().word(), principal.name()),
            operation: O::OPERATION.name,
            key: row(&key.to_string()).ok_or(Fault::invalid("key"))?,
            content: request.write().to_string(),
        })
    }
}

/// The bytes of a UUID in its usual text form.
fn row(uuid: &str) -> Option<RowId> {
    let digits: String = uuid.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).ok()?;
    Some(RowId::new(number.to_be_bytes()))
}

impl Ledger {
    /// The first answer of this key, or nothing where the change is still to be made. Until the
    /// transaction ends, nobody else can use the key.
    pub(crate) async fn first_answer<A: Wire>(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
    ) -> Result<Option<A>, Fault> {
        let params = (&*once.caller, once.operation, once.key, &*once.content);
        let (outcome, answer) = tx
            .optional::<TakeKey>(params)
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        match (outcome.as_str(), answer) {
            ("NEW", None) => Ok(None),
            ("SAME", Some(answer)) => {
                let value = serde_json::from_str(&answer).map_err(|_| Fault::Damaged("answer"))?;
                let answer = A::accept(value).map_err(|_| Fault::Damaged("answer"))?;
                Ok(Some(answer))
            }
            ("KEY_REUSED", None) => Err(Fault::General(kit_errors::GeneralError::KeyReused)),
            _ => Err(Fault::Damaged("outcome")),
        }
    }

    pub(crate) async fn keep_answer(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        answer: &impl Wire,
    ) -> Result<(), Fault> {
        let answer = answer.write().to_string();
        let params = (
            &*once.caller,
            once.operation,
            once.key,
            &*once.content,
            &*answer,
        );
        tx.optional::<KeepAnswer>(params).await?;
        Ok(())
    }
}
