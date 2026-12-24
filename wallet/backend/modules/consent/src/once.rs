// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One answer for each key of a caller and an operation. The request is kept as a keyed hash
//! and the answer sealed, because both can hold what a person wrote.

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{Digest, RowId, Tx};
use kit_errors::GeneralError;

use crate::fault::{Fault, read};
use crate::module::ConsentModule;
use crate::queries::{KeepAnswer, TakeKey};

pub(crate) struct Once {
    caller: String,
    operation: &'static str,
    key: RowId,
    content: Digest,
}

/// The bytes of a UUID in its usual text form.
pub(crate) fn row_of(uuid: &str) -> Option<RowId> {
    let digits: String = uuid.chars().filter(|c| *c != '-').collect();
    let number = u128::from_str_radix(&digits, 16).ok()?;
    Some(RowId::new(number.to_be_bytes()))
}

impl ConsentModule {
    /// The first answer of this key, or the right to make the change. Until the transaction
    /// ends, nobody else can use the key.
    pub(crate) async fn first_answer<O: Declared, A: Wire>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<(Once, Option<A>), Fault> {
        let principal = admitted.principal();
        let key = admitted.key().ok_or(Fault::invalid("key"))?;
        let caller = format!("{}:{}", principal.caller().word(), principal.name());
        let written = request.write().to_string();
        let once = Once {
            content: self.secrets.hash("request", &[written.as_bytes()])?,
            caller,
            operation: O::OPERATION.name,
            key: row_of(key.as_str()).ok_or(Fault::invalid("key"))?,
        };
        let params = (&*once.caller, once.operation, once.key, once.content);
        let (outcome, answer) = tx
            .optional::<TakeKey>(params)
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        match (outcome.as_str(), answer) {
            ("NEW", None) => Ok((once, None)),
            ("SAME", Some(sealed)) => {
                let answer = read(&self.secrets.open(once.operation, &sealed)?)?;
                Ok((once, Some(answer)))
            }
            ("KEY_REUSED", None) => Err(GeneralError::KeyReused.into()),
            _ => Err(Fault::Damaged("outcome")),
        }
    }

    pub(crate) async fn keep_answer(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
        answer: &impl Wire,
    ) -> Result<(), Fault> {
        let written = answer.write().to_string();
        let sealed = self.secrets.seal(once.operation, &written)?;
        let params = (
            &*once.caller,
            once.operation,
            once.key,
            once.content,
            &*sealed,
        );
        tx.optional::<KeepAnswer>(params).await?;
        Ok(())
    }
}
