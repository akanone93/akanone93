// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Keys and keyed hashes. A request holds names and numbers, so only its keyed hash is stored,
//! and an answer is stored without any name.

use aws_lc_rs::hmac;
use kit_contract::{Admitted, Declared, Wire};
use kit_db::{Digest, RowId, Tx};
use kit_errors::GeneralError;

use crate::fault::{Fault, invalid};
use crate::queries::{InsertKey, KeepAnswer, ReadKey};

/// The key of the keyed hashes, handed in when the module is built.
pub(crate) struct Keys(hmac::Key);

impl Keys {
    pub(crate) fn new(secret: &[u8]) -> Self {
        Self(hmac::Key::new(hmac::HMAC_SHA256, secret))
    }

    /// Each use has a label and each part its length in front.
    pub(crate) fn hash(&self, label: &str, parts: &[&[u8]]) -> [u8; 32] {
        let mut context = hmac::Context::with_key(&self.0);
        for part in core::iter::once(&label.as_bytes()).chain(parts) {
            context.update(&u64::try_from(part.len()).unwrap_or(u64::MAX).to_be_bytes());
            context.update(part);
        }
        let mut hash = [0_u8; 32];
        for (place, byte) in hash.iter_mut().zip(context.sign().as_ref()) {
            *place = *byte;
        }
        hash
    }

    /// 16 bytes for an ID or a key of another part.
    pub(crate) fn short(&self, label: &str, parts: &[&[u8]]) -> [u8; 16] {
        let mut short = [0_u8; 16];
        for (place, byte) in short.iter_mut().zip(self.hash(label, parts)) {
            *place = byte;
        }
        short
    }
}

/// A change that was asked for under a key.
pub(crate) struct Once {
    caller: String,
    operation: &'static str,
    key: RowId,
    content: Digest,
}

impl Once {
    pub(crate) fn of<O: Declared>(
        keys: &Keys,
        admitted: &Admitted<O>,
        request: &O::Request,
    ) -> Result<Self, Fault> {
        let principal = admitted.principal();
        let key = admitted.key().ok_or(invalid("key"))?.to_string();
        let digits: String = key.chars().filter(|c| *c != '-').collect();
        let key = u128::from_str_radix(&digits, 16).map_err(|_| invalid("key"))?;
        let content = request.write().to_string();
        Ok(Self {
            caller: format!("{}:{}", principal.caller().word(), principal.name()),
            operation: O::OPERATION.name,
            key: RowId::new(key.to_be_bytes()),
            content: Digest::new(keys.hash("content", &[content.as_bytes()])),
        })
    }

    /// The keys of a job, the same each time it does this step.
    pub(crate) fn job(keys: &Keys, operation: &'static str, parts: &[&[u8]]) -> Self {
        Self {
            caller: "job".to_owned(),
            operation,
            key: RowId::new(keys.short(operation, parts)),
            content: Digest::new(keys.hash("content", parts)),
        }
    }

    /// A key for another part, the same for every repeat of this request.
    pub(crate) fn derive(&self, keys: &Keys, label: &str) -> [u8; 16] {
        let parts: [&[u8]; 3] = [
            self.caller.as_bytes(),
            self.operation.as_bytes(),
            self.key.as_bytes(),
        ];
        keys.short(label, &parts)
    }

    /// Takes the key, and gives the first answer where there is one. The same key with other
    /// content is refused.
    pub(crate) async fn take(&self, tx: &mut Tx<'_>) -> Result<Option<String>, Fault> {
        let params = (&*self.caller, self.operation, self.key, self.content);
        tx.run::<InsertKey>(params).await?;
        let found = tx.optional::<ReadKey>(params).await?;
        let (same, answer) = found.ok_or(Fault::Damaged("key"))?;
        if !same {
            return Err(Fault::General(GeneralError::KeyReused));
        }
        Ok(answer)
    }

    /// Keeps the answer, unless one is kept already; gives the one that counts.
    pub(crate) async fn keep(&self, tx: &mut Tx<'_>, answer: &str) -> Result<String, Fault> {
        let params = (&*self.caller, self.operation, self.key, answer);
        tx.run::<KeepAnswer>(params).await?;
        let read = (&*self.caller, self.operation, self.key, self.content);
        let kept = tx.optional::<ReadKey>(read).await?;
        kept.and_then(|(_, answer)| answer)
            .ok_or(Fault::Damaged("key"))
    }
}

/// A stored answer in its type.
pub(crate) fn answer<A: Wire>(stored: &str) -> Result<A, Fault> {
    let value = serde_json::from_str(stored).map_err(|_| Fault::Damaged("answer"))?;
    A::accept(value).map_err(|_| Fault::Damaged("answer"))
}
