// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One answer for each key of a caller and an operation. Answers are kept sealed, because they
//! can hold personal values.

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;
use proofs::Hash;

use crate::Outside;
use crate::fault::Fault;
use crate::module::{Core, uuid_row};
use crate::queries::{KeepAnswer, TakeKey};

/// A change that was asked for under a key: either its first answer, or the right to make it.
pub(crate) struct Once {
    caller: String,
    operation: &'static str,
    key: RowId,
    content: Hash,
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
            key: uuid_row(&key.to_string()).ok_or(Fault::invalid("key"))?,
            content: Hash::of(request.write().to_string().as_bytes()),
        })
    }

    fn place(&self) -> Vec<u8> {
        [
            self.caller.as_bytes(),
            self.operation.as_bytes(),
            self.key.as_bytes(),
        ]
        .join(&0)
    }
}

impl<O: Outside> Core<O> {
    /// The first answer of this key, or nothing where the change is still to be made. Until the
    /// transaction ends, nobody else can use the key.
    pub(crate) async fn first_answer<A: Wire>(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
    ) -> Result<Option<A>, Fault> {
        let content: &[u8] = once.content.as_bytes();
        let params = (&*once.caller, once.operation, once.key, content);
        let row = tx.optional::<TakeKey>(params).await?;
        let (outcome, answer) = row.ok_or(Fault::Damaged)?;
        match (outcome.as_str(), answer) {
            ("NEW", None) => Ok(None),
            ("SAME", Some(sealed)) => {
                let text = self.secrets.open(&once.place(), &sealed)?;
                let value = serde_json::from_str(&text).map_err(|_| Fault::Damaged)?;
                A::accept(value).map(Some).map_err(|_| Fault::Damaged)
            }
            ("KEY_REUSED", None) => Err(Fault::General(GeneralError::KeyReused)),
            _ => Err(Fault::Damaged),
        }
    }

    pub(crate) async fn keep_answer(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        answer: &impl Wire,
    ) -> Result<(), Fault> {
        let text = answer.write().to_string();
        let sealed = self.secrets.seal(&once.place(), text.as_bytes())?;
        let content: &[u8] = once.content.as_bytes();
        let params = (&*once.caller, once.operation, once.key, content, &*sealed);
        tx.optional::<KeepAnswer>(params).await?;
        Ok(())
    }
}
