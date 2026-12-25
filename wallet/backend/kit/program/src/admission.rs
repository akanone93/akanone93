// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who asks, for one call over the network. A module counts only with the program of its
//! certificate; a person only with a pass that this part has checked itself (`ARC-087`).

use std::sync::Arc;
use std::time::Duration;

use kit_contract::{Call, Module, Operation, Principal, UuidText};
use kit_errors::GeneralError;
use kit_ids::Instant;
use kit_request::{PassFault, Passed, Peer, Received, deadline};

use crate::ground::{Asked, Audit};

/// The time of a call whose caller names none.
pub(crate) const DEFAULT_TIME: Duration = Duration::from_secs(10);

/// What the headers of a call say.
#[derive(Clone, Copy, Default)]
pub(crate) struct Headers<'a> {
    pub(crate) module: Option<&'a str>,
    pub(crate) purpose: Option<&'a str>,
    pub(crate) pass: Option<&'a str>,
    pub(crate) assertion: Option<&'a str>,
    pub(crate) key: Option<&'a str>,
    pub(crate) timeout: Option<&'a str>,
}

/// A call that may be carried out.
pub(crate) struct Admission {
    pub(crate) module: Option<Module>,
    pub(crate) call: Call,
    pub(crate) passed: Option<Arc<Passed>>,
}

/// Why it may not.
#[derive(Clone, Copy)]
pub(crate) enum Denied {
    Call(GeneralError),
    Pass(PassFault),
}

impl From<GeneralError> for Denied {
    fn from(error: GeneralError) -> Self {
        Self::Call(error)
    }
}

impl From<PassFault> for Denied {
    fn from(fault: PassFault) -> Self {
        Self::Pass(fault)
    }
}

fn named(peer: &Peer, headers: Headers<'_>) -> Result<Option<(Module, Principal)>, Denied> {
    let refused = GeneralError::NotAllowed;
    let Some(claimed) = headers.module else {
        return Ok(None);
    };
    let mut modules = Module::ALL.iter().copied();
    let module = modules.find(|m| m.name() == claimed).ok_or(refused)?;
    let purpose = headers.purpose.ok_or(refused)?;
    Ok(Some((module, peer.module(module, purpose)?)))
}

pub(crate) async fn admit<A: Audit>(
    audit: &A,
    asked: &Asked,
    operation: &'static Operation,
    peer: Peer,
    headers: Headers<'_>,
    content: &[u8],
    now: Instant,
) -> Result<Admission, Denied> {
    let refused = GeneralError::NotAllowed;
    let caller = named(&peer, headers)?;
    let module = caller.as_ref().map(|(module, _)| *module);
    let (principal, passed) = match headers.pass {
        None => (caller.ok_or(refused)?.1, None),
        Some(pass) => {
            // Without a module, only a program of the edge brings a person.
            if caller.is_none() && !matches!(peer.part(), kit_request::Part::Edge(_)) {
                return Err(refused.into());
            }
            let received = Received {
                pass: pass.as_bytes(),
                operation,
                content,
                edge: None,
                assertion: headers.assertion,
            };
            let passed = audit.pass(asked, &received, now).await?;
            let rights = match passed.acting_for() {
                None => Vec::new(),
                Some(_) => audit.rights(&passed, operation).await.ok_or(refused)?,
            };
            // A named pass is brought by the module of its operation and by nobody else.
            let named = operation.named_passes().next().is_some();
            if let Some((module, _)) = &caller
                && named
            {
                let package = passed
                    .operation()
                    .split_once('.')
                    .map(|(package, _)| package);
                if package != Some(module.package()) {
                    return Err(refused.into());
                }
            }
            let principal = match caller {
                Some((_, module)) => passed.on_behalf(module, rights, now)?,
                // No signed list of the rights of staff can be checked yet, so a person of the
                // staff holds none (`STF-020`).
                None if passed.party().is_none() => passed.staff([], now)?,
                None => passed.person(rights, now)?,
            };
            (principal, Some(Arc::new(passed)))
        }
    };
    let wanted = headers.timeout.and_then(|v| v.parse().ok());
    let until = deadline(wanted.map(Duration::from_millis), DEFAULT_TIME, now);
    let mut call = Call::new(principal, until);
    if let Some(key) = headers.key {
        let field = "idempotency_key";
        let invalid = |_| GeneralError::InvalidRequest { field };
        call = call.with_key(UuidText::parse(key).map_err(invalid)?);
    }
    Ok(Admission {
        module,
        call,
        passed,
    })
}
