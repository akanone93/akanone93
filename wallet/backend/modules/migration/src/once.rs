// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One effect for each key of a caller and an operation.

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;

use crate::fault::{DAMAGED, Fault};
use crate::queries::{KeepAnswer, TakeKey};
use crate::secrets::Keys;

/// A change asked for under a key: either its first answer, or the right to make it.
#[derive(Clone)]
pub(crate) struct Once {
    caller: String,
    operation: String,
    key: RowId,
    mark: [u8; 32],
}

impl Once {
    /// The key and the keyed mark of the whole request. `part` keeps the calls for the
    /// parts of one file apart, which share their key.
    pub(crate) fn of<O: Declared>(
        keys: &Keys,
        admitted: &Admitted<O>,
        request: &impl Wire,
        part: u32,
    ) -> Result<Self, Fault> {
        let principal = admitted.principal();
        let key = admitted.key().ok_or(Fault::invalid("key"))?;
        let key = crate::secrets::uuid_row(&key.to_string()).ok_or(Fault::invalid("key"))?;
        let content = request.write().to_string();
        Ok(Self {
            caller: format!("{}:{}", principal.caller().word(), principal.name()),
            operation: format!("{}/{part}", O::OPERATION.name),
            key,
            mark: keys.mark("request", &[content.as_bytes()]),
        })
    }

    /// The kept answer of a repeat. Until the transaction ends nobody else can use the key.
    pub(crate) async fn answer<A: Wire>(&self, tx: &mut Tx<'_>) -> Result<Option<A>, Fault> {
        let params = (&*self.caller, &*self.operation, self.key, &self.mark[..]);
        let (outcome, answer) = tx.optional::<TakeKey>(params).await?.ok_or(DAMAGED)?;
        match outcome.as_str() {
            "NEW" => Ok(None),
            "SAME" => read(&answer.ok_or(DAMAGED)?).map(Some),
            "KEY_REUSED" => Err(Fault::General(GeneralError::KeyReused)),
            _ => Err(DAMAGED),
        }
    }

    /// Keeps the first answer and gives it back.
    pub(crate) async fn keep<A: Wire>(&self, tx: &mut Tx<'_>, answer: A) -> Result<A, Fault> {
        let text = answer.write().to_string();
        let params = (
            &*self.caller,
            &*self.operation,
            self.key,
            &self.mark[..],
            &*text,
        );
        tx.optional::<KeepAnswer>(params).await?.ok_or(DAMAGED)?;
        Ok(answer)
    }
}

/// A value from the text of its JSON form.
pub(crate) fn read<A: Wire>(text: &str) -> Result<A, Fault> {
    let value = serde_json::from_str(text).map_err(|_| DAMAGED)?;
    A::accept(value).map_err(|_| DAMAGED)
}
