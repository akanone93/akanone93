// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One answer for each key of a caller and an operation. The answers are results of a person
//! and are deleted with them.

use kit_contract::{Admitted, Declared, Wire};
use kit_db::Tx;
use kit_errors::GeneralError;

use crate::Fault;
use crate::queries::{KeepAnswer, TakeKey};

/// A change that was asked for under a key: either its first answer, or the right to make it.
pub(crate) struct Once {
    caller: String,
    operation: &'static str,
    key: String,
    content: String,
}

impl Once {
    pub(crate) fn of<O: Declared>(
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<Self, Fault> {
        let scope = admitted.scope().ok_or(Fault::invalid("idempotency_key"))?;
        Ok(Self {
            caller: scope.principal,
            operation: O::OPERATION.name,
            key: scope.key,
            content: request.write().to_string(),
        })
    }

    /// The first answer of this key, or nothing where the change is still to be made. Until the
    /// transaction ends, nobody else can use the key.
    pub(crate) async fn first<A: Wire>(&self, tx: &mut Tx<'_>) -> Result<Option<A>, Fault> {
        let params = (&*self.caller, self.operation, &*self.key, &*self.content);
        let (outcome, answer) = tx
            .optional::<TakeKey>(params)
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        match (outcome.as_str(), answer) {
            ("NEW", None) => Ok(None),
            ("SAME", Some(answer)) => serde_json::from_str(&answer)
                .ok()
                .and_then(|value| A::read(value).ok())
                .map(Some)
                .ok_or(Fault::Damaged("answer")),
            ("KEY_REUSED", None) => Err(Fault::General(GeneralError::KeyReused)),
            _ => Err(Fault::Damaged("outcome")),
        }
    }

    pub(crate) async fn keep(
        &self,
        tx: &mut Tx<'_>,
        of: (&str, i64),
        answer: &impl Wire,
    ) -> Result<(), Fault> {
        let answer = answer.write().to_string();
        let params = (
            &*self.caller,
            self.operation,
            &*self.key,
            &*self.content,
            &*answer,
            of.0,
            of.1,
        );
        tx.run::<KeepAnswer>(params).await?;
        Ok(())
    }
}
