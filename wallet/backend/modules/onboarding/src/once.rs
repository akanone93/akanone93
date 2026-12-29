// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One answer for each key of a caller and an operation. The request is kept as a keyed hash
//! and the answer sealed, because both can hold what a person wrote.

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{Digest, RowId, Tx};
use kit_errors::GeneralError;

use crate::app::row_of;
use crate::fault::{Fault, read};
use crate::module::OnboardingModule;
use crate::ports::Ports;
use crate::queries::{KeepAnswer, TakeKey};

#[derive(Clone)]
pub(crate) struct Once {
    caller: String,
    operation: &'static str,
    key: RowId,
    content: Digest,
}

impl<P: Ports> OnboardingModule<P> {
    pub(crate) fn once<O: Declared>(
        &self,
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<Once, Fault> {
        let principal = admitted.principal();
        let key = admitted.key().ok_or(Fault::invalid("key"))?;
        // Before sign-in nobody has a name: the phone keeps the keys of two apart.
        let device = principal.device().map(|d| d.id.to_string());
        let caller = format!(
            "{}:{}:{}",
            principal.caller().word(),
            principal.name(),
            device.unwrap_or_default()
        );
        let written = request.write().to_string();
        Ok(Once {
            content: self.secrets.hash("request", &[written.as_bytes()])?,
            caller,
            operation: O::OPERATION.name,
            key: row_of(key.as_str()).ok_or(Fault::invalid("key"))?,
        })
    }

    /// The first answer of this key, or nothing where the change is still to be made. Until
    /// the transaction ends, nobody else can use the key.
    pub(crate) async fn first_answer<A: Wire>(
        &self,
        tx: &mut Tx<'_>,
        once: &Once,
    ) -> Result<Option<A>, Fault> {
        let params = (&*once.caller, once.operation, once.key, once.content);
        let (outcome, answer) = tx
            .optional::<TakeKey>(params)
            .await?
            .ok_or(Fault::Damaged("answer"))?;
        match (outcome.as_str(), answer) {
            ("NEW", None) => Ok(None),
            ("SAME", Some(sealed)) => {
                let text = self.secrets.open_text(once.operation, &sealed)?;
                Ok(Some(read(&text)?))
            }
            ("KEY_REUSED", None) => Err(GeneralError::KeyReused.into()),
            _ => Err(Fault::Damaged("outcome")),
        }
    }

    /// Takes the key of a request whose answer is never stored: other content under it is
    /// refused, the same content is carried out again.
    pub(crate) async fn take_key(&self, tx: &mut Tx<'_>, once: &Once) -> Result<(), Fault> {
        let params = (&*once.caller, once.operation, once.key, once.content);
        let taken = tx.optional::<TakeKey>(params).await?;
        match taken.ok_or(Fault::Damaged("answer"))?.0.as_str() {
            "NEW" => {
                let none: &[u8] = &[];
                let params = (&*once.caller, once.operation, once.key, once.content, none);
                tx.run::<KeepAnswer>(params).await?;
                Ok(())
            }
            "SAME" => Ok(()),
            "KEY_REUSED" => Err(GeneralError::KeyReused.into()),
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
        let sealed = self.secrets.seal(once.operation, written.as_bytes())?;
        let params = (
            &*once.caller,
            once.operation,
            once.key,
            once.content,
            &*sealed,
        );
        tx.run::<KeepAnswer>(params).await?;
        Ok(())
    }
}
