// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A call without a person at the receiving part (`ARC-088`): only the registered members of
//! the answer go back, the records are counted, and above the rate of the purpose nothing goes
//! back.

use std::sync::Arc;

use bytes::Bytes;
use connectrpc::ConnectError;
use kit_contract::{Call, Operation, Principal};
use kit_errors::{Class, Failure, GeneralError};
use kit_ids::Instant;
use kit_request::{Granted, PurposeRefusal, Purposes, Refused};
use serde_json::Value;

use crate::ground::{Asked, Audit};
use crate::part::Common;
use crate::run::StartFault;
use crate::server::{Served, refusal};

/// What a call without a person is held to.
pub(crate) enum Held {
    /// Not a call without a person, or one that no rule is needed for.
    Free,
    /// Admitted, with what it gets.
    To(Granted),
}

/// The module of a call that no person stands behind.
pub(crate) fn without_person(call: &Call, passed: bool) -> Option<&Principal> {
    let principal = call.principal();
    let module = principal.calling_module().is_some();
    (module && !passed && principal.party().is_none()).then_some(principal)
}

/// Admits one record of the call before any work is done.
pub(crate) fn admit(
    rules: Option<&Purposes>,
    principal: &Principal,
    operation: &'static Operation,
    now: Instant,
) -> Result<Held, PurposeRefusal> {
    let name = operation.full_name;
    let governed = rules.map_or_else(|| Purposes::needs_rule(name), |rules| rules.governs(name));
    if !governed {
        return Ok(Held::Free);
    }
    let rules = rules.ok_or(PurposeRefusal::Unknown)?;
    rules.admit(principal, name, 1, now).map(Held::To)
}

/// The records of an answer: the entries of its lists, and one without a list.
fn records(answer: &kit_contract::Object) -> u32 {
    let lists = answer.values().filter_map(Value::as_array);
    let entries = lists.map(Vec::len).fold(0, usize::saturating_add);
    u32::try_from(entries.max(1)).unwrap_or(u32::MAX)
}

/// The answer with the registered members alone, and how many records it holds; nothing for
/// an answer that is no object. The records of a read above the first are counted here.
pub(crate) fn cut(
    rules: Option<&Purposes>,
    granted: &Granted,
    principal: &Principal,
    operation: &'static Operation,
    body: &[u8],
    now: Instant,
) -> Result<Option<(Vec<u8>, u32)>, PurposeRefusal> {
    let Ok(Value::Object(mut answer)) = serde_json::from_slice(body) else {
        return Ok(None);
    };
    let count = records(&answer);
    // A change has happened already: it is not made unknown by counting more of its answer.
    let more = count.saturating_sub(1);
    if more > 0 && !operation.changes() {
        let rules = rules.ok_or(PurposeRefusal::Unknown)?;
        rules.admit(principal, operation.full_name, more, now)?;
    }
    granted.keep(&mut answer);
    Ok(Some((
        Value::Object(answer).to_string().into_bytes(),
        count,
    )))
}

impl<F, A: Audit> Served<F, A> {
    /// The refusal of a call without a person, with its record.
    async fn unpurposed(
        &self,
        asked: &Asked,
        operation: &'static Operation,
        principal: &Principal,
        refused: PurposeRefusal,
    ) -> ConnectError {
        let class = Failure::from(GeneralError::from(refused)).class();
        let told = Refused::Purpose(principal, refused);
        let held = self.audit.refused(asked, operation, told).await;
        refusal(if held { class } else { Class::Unavailable })
    }

    /// What a call is held to, decided before its work.
    pub(crate) async fn holding(
        &self,
        asked: &Asked,
        operation: &'static Operation,
        call: &Call,
        passed: bool,
        now: Instant,
    ) -> Result<Held, ConnectError> {
        let Some(principal) = without_person(call, passed) else {
            return Ok(Held::Free);
        };
        match admit(self.purposes.as_deref(), principal, operation, now) {
            Ok(held) => Ok(held),
            Err(refused) => Err(self.unpurposed(asked, operation, principal, refused).await),
        }
    }

    /// The answer as the caller gets it: for a call that is held to a purpose, cut to it,
    /// counted and recorded.
    pub(crate) async fn held_to(
        &self,
        asked: &Asked,
        operation: &'static Operation,
        call: &Call,
        held: &Held,
        body: Vec<u8>,
    ) -> Result<Bytes, ConnectError> {
        let Held::To(granted) = held else {
            return Ok(Bytes::from(body));
        };
        let principal = call.principal();
        let rules = self.purposes.as_deref();
        let now = self.time.now();
        let (body, records) = match cut(rules, granted, principal, operation, &body, now) {
            Ok(cut) => cut.ok_or_else(|| refusal(Class::Unavailable))?,
            Err(refused) => {
                return Err(self.unpurposed(asked, operation, principal, refused).await);
            }
        };
        let records = u64::from(records);
        if !self.audit.read(asked, principal, operation, records).await {
            return Err(refusal(Class::Unavailable));
        }
        Ok(Bytes::from(body))
    }
}

impl Common {
    /// The registered purposes (`ARC-088`): the file `purposes` in the folder of keys, as
    /// [`Purposes::read`] takes it.
    ///
    /// # Errors
    /// For a file that cannot be read completely.
    pub fn purposes(&self) -> Result<Option<Arc<Purposes>>, StartFault> {
        let unread = StartFault::Keys("the purposes");
        match std::fs::read_to_string(self.keys.join("purposes")) {
            Ok(text) => Purposes::read(&text)
                .map(|purposes| Some(Arc::new(purposes)))
                .ok_or(unread),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(unread),
        }
    }
}
