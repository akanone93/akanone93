// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One effect for each key: the first answer is kept in the transaction of its change.

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{Context, RowId, Tx};
use kit_errors::GeneralError;

use crate::fault::{DAMAGED, Fault};
use crate::queries::{KeepAnswer, Known, TakeKey};

pub(crate) struct Once {
    caller: String,
    operation: &'static str,
    key: RowId,
    content: String,
}

fn accept<A: Wire>(text: &str) -> Result<A, Fault> {
    let value = serde_json::from_str(text).map_err(|_| DAMAGED)?;
    A::accept(value).map_err(|_| DAMAGED)
}

impl Once {
    pub(crate) fn of<O: Declared>(
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<Self, Fault> {
        Self::named(admitted, request, &admitted.principal().name())
    }

    /// The same for a caller whom only a key of a shop names: two shops never share an answer.
    pub(crate) fn named<O: Declared>(
        admitted: &Admitted<O>,
        request: &O::Request,
        name: &str,
    ) -> Result<Self, Fault> {
        let principal = admitted.principal();
        let key = admitted
            .key()
            .ok_or(GeneralError::InvalidRequest { field: "key" })?
            .to_string();
        let digits: String = key.chars().filter(|c| *c != '-').collect();
        let number = u128::from_str_radix(&digits, 16)
            .map_err(|_| GeneralError::InvalidRequest { field: "key" })?;
        Ok(Self {
            caller: format!("{}:{}", principal.caller().word(), name),
            operation: O::OPERATION.name,
            key: RowId::new(number.to_be_bytes()),
            content: request.write().to_string(),
        })
    }

    /// The name of this request for a module outside, the same on every repeat.
    pub(crate) fn reference(&self) -> String {
        format!("{}/{}/{:?}", self.caller, self.operation, self.key)
    }

    /// The answer of an earlier try, asked before anything outside is called.
    pub(crate) async fn known<A: Wire + Send>(
        &self,
        ctx: &mut Context,
    ) -> Result<Option<A>, Fault> {
        let found = ctx
            .read_boxed(|tx| {
                Box::pin(async move {
                    let params = (&*self.caller, self.operation, self.key, &*self.content);
                    Ok::<_, Fault>(tx.optional::<Known>(params).await?)
                })
            })
            .await?;
        match found {
            None => Ok(None),
            Some((true, answer)) => Ok(Some(accept(&answer)?)),
            Some((false, _)) => Err(GeneralError::KeyReused.into()),
        }
    }

    /// Takes the key until the transaction ends and gives the first answer where one is kept.
    pub(crate) async fn take<A: Wire>(&self, tx: &mut Tx<'_>) -> Result<Option<A>, Fault> {
        let params = (&*self.caller, self.operation, self.key, &*self.content);
        let (outcome, answer) = tx.optional::<TakeKey>(params).await?.ok_or(DAMAGED)?;
        match (outcome.as_str(), answer) {
            ("NEW", None) => Ok(None),
            ("SAME", Some(answer)) => Ok(Some(accept(&answer)?)),
            ("KEY_REUSED", None) => Err(GeneralError::KeyReused.into()),
            _ => Err(DAMAGED),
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
