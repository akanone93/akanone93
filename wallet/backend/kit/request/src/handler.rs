// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The handler between a transport and a module (`ARC-005`): it reads, delegates and writes.
//! Rights and approvals are checked behind the door from the declaration (`ARC-036`), and every
//! failure leaves in the form of the errors contract (`ARC-031`), so that a module behaves the
//! same inside one program and between two (`ARC-009`).

use core::fmt;

use kit_contract::{Body, Call, Door, Halted};
use kit_errors::{Class, Failure, Outward};

use crate::input::read_body;

/// What goes back.
pub struct Reply {
    /// The class for the transport; nothing for an answer.
    pub class: Option<Class>,
    /// The answer or the error as JSON.
    pub body: Vec<u8>,
}

impl fmt::Debug for Reply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Reply({:?})", self.class)
    }
}

fn refusal(outward: &Outward) -> Reply {
    Reply {
        class: Some(outward.class()),
        body: outward.to_json().to_string().into_bytes(),
    }
}

/// Carries out one operation for a call whose principal the part has built from its own checks.
pub async fn serve<D: Door>(
    door: &D,
    call: &Call,
    operation: &str,
    request: &[u8],
    most: usize,
    trace_id: &str,
) -> Reply {
    let body = match read_body(request, most) {
        Ok(body) => body,
        Err(error) => return refusal(&Outward::refusal(&Failure::from(error), trace_id)),
    };
    match door.call(call, operation, body).await.map(Body::into_value) {
        Ok(answer) => Reply {
            class: None,
            body: answer.to_string().into_bytes(),
        },
        Err(Halted::Refused(refused)) => refusal(&Outward::refusal(&refused.failure, trace_id)),
        Err(Halted::Unknown(unresolved)) => refusal(&Outward::unresolved(&unresolved, trace_id)),
    }
}
