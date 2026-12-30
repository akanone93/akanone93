// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One answer for each key of a caller and an operation.

use kit_contract::{Admitted, Declared, Wire};
use kit_db::Tx;
use kit_errors::GeneralError;

use crate::Fault;
use crate::module::session_party;
use crate::queries::{KeepAnswer, RecordAction, TakeKey};

/// A change that was asked for under a key: either its first answer, or the right to make it.
pub(crate) struct Once {
    caller: String,
    operation: &'static str,
    key: String,
    content: String,
    /// The organisation and the person, where a person acts for a company (BUS-114).
    record: Option<(String, String)>,
}

impl Once {
    pub(crate) fn of<O: Declared>(
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<Self, Fault> {
        // The scope keeps the answers of each organisation apart.
        let scope = admitted.scope().ok_or(Fault::invalid("idempotency_key"))?;
        Ok(Self {
            caller: scope.principal,
            operation: O::OPERATION.name,
            key: scope.key,
            content: request.write().to_string(),
            record: admitted
                .principal()
                .acting_for()
                .map(|whom| whom.whom().to_string())
                .zip(session_party(admitted).ok().map(|p| p.to_string())),
        })
    }

    /// The same for a request that brings a file: its content is kept nowhere, only its hash,
    /// which the caller has compared with the content.
    pub(crate) fn of_document<O: Declared>(
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<Self, Fault> {
        let mut content = request.write();
        let part = content
            .get_mut("document")
            .and_then(|part| part.get_mut("content"));
        *part.ok_or(Fault::invalid("document"))? = serde_json::Value::Null;
        let once = Self::of(admitted, request)?;
        Ok(Self {
            content: content.to_string(),
            ..once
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
            ("SAME", Some(answer)) => crate::module::read_answer(&answer).map(Some),
            ("KEY_REUSED", None) => Err(Fault::General(GeneralError::KeyReused)),
            _ => Err(Fault::Damaged("outcome")),
        }
    }

    pub(crate) async fn keep(&self, tx: &mut Tx<'_>, answer: &impl Wire) -> Result<(), Fault> {
        let answer = answer.write().to_string();
        let params = (
            &*self.caller,
            self.operation,
            &*self.key,
            &*self.content,
            &*answer,
        );
        tx.optional::<KeepAnswer>(params).await?;
        if let Some((organisation, person)) = &self.record {
            let params = (&**organisation, &**person, self.operation, &*self.content);
            tx.optional::<RecordAction>(params).await?;
        }
        Ok(())
    }
}
