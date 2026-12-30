// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One answer for each key of a caller and an operation, and for each part of a file.

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;

use crate::fault::Fault;
use crate::queries::{KeepAnswer, TakeKey};
use crate::seal::Keys;

/// A change that was asked for under a key.
pub(crate) struct Once {
    caller: String,
    operation: &'static str,
    pub(crate) key: RowId,
    part: i32,
    content: Vec<u8>,
}

impl Once {
    pub(crate) fn of<O: Declared>(
        keys: &Keys,
        admitted: &Admitted<O>,
        request: &O::Request,
        part: i32,
    ) -> Result<Self, Fault> {
        let principal = admitted.principal();
        let key = admitted.key().ok_or(Fault::invalid("key"))?;
        let digits: String = key.as_str().chars().filter(|c| *c != '-').collect();
        let key = u128::from_str_radix(&digits, 16).map_err(|_| Fault::invalid("key"))?;
        Ok(Self {
            caller: format!("{}:{}", principal.caller().word(), principal.name()),
            operation: O::OPERATION.name,
            key: RowId::new(key.to_be_bytes()),
            part,
            content: keys.hash(&request.write().to_string()),
        })
    }

    /// The first answer of this key, or nothing where the change is still to be made. Until the
    /// transaction ends, nobody else can use the key.
    pub(crate) async fn first<A: Wire>(
        &self,
        keys: &Keys,
        tx: &mut Tx<'_>,
    ) -> Result<Option<A>, Fault> {
        let params = (
            &*self.caller,
            self.operation,
            self.key,
            self.part,
            &*self.content,
        );
        let (outcome, answer) = tx
            .optional::<TakeKey>(params)
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        match (outcome.as_str(), answer) {
            ("NEW", None) => Ok(None),
            ("SAME", Some(sealed)) => {
                let plain = keys.open(self.key, &sealed)?;
                let value = serde_json::from_slice(&plain).map_err(|_| Fault::Damaged("answer"))?;
                A::accept(value)
                    .map(Some)
                    .map_err(|_| Fault::Damaged("answer"))
            }
            // The case that the answer was about is deleted, and its words with it: the change
            // was made, and is not made again.
            ("SAME", None) => Err(Fault::not_found()),
            ("KEY_REUSED", None) => Err(Fault::General(GeneralError::KeyReused)),
            _ => Err(Fault::Damaged("outcome")),
        }
    }

    pub(crate) async fn keep(
        &self,
        keys: &Keys,
        tx: &mut Tx<'_>,
        answer: &impl Wire,
    ) -> Result<(), Fault> {
        self.store(keys, tx, None, answer).await
    }

    /// Keeps an answer that holds words of a case or conversation: they go when it is deleted.
    pub(crate) async fn keep_about(
        &self,
        keys: &Keys,
        tx: &mut Tx<'_>,
        subject: RowId,
        answer: &impl Wire,
    ) -> Result<(), Fault> {
        self.store(keys, tx, Some(subject), answer).await
    }

    async fn store(
        &self,
        keys: &Keys,
        tx: &mut Tx<'_>,
        subject: Option<RowId>,
        answer: &impl Wire,
    ) -> Result<(), Fault> {
        let sealed = keys.seal(self.key, answer.write().to_string().as_bytes())?;
        let params = (
            &*self.caller,
            self.operation,
            self.key,
            self.part,
            &*self.content,
            &*sealed,
            subject,
        );
        tx.run::<KeepAnswer>(params).await?;
        Ok(())
    }
}
