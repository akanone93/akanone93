// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! An interface that is called by name with JSON.

use core::fmt;
use core::future::Future;

use kit_errors::GeneralError;
use serde_json::Value;

use crate::{Access, Admitted, Call, Caller, Declared, Halted, Operation, Wire};

/// A request or an answer in its JSON form. It can hold data of a person, so its `Debug` shows
/// nothing.
#[derive(Clone, PartialEq, Eq)]
pub struct Body(Value);

impl Body {
    /// A message.
    #[must_use]
    pub const fn new(value: Value) -> Self {
        Self(value)
    }

    /// The JSON value, to be sent or compared, never to be logged.
    #[must_use]
    pub fn into_value(self) -> Value {
        self.0
    }
}

impl fmt::Debug for Body {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Body(..)")
    }
}

/// All operations of one interface, called by name. The suites know an implementation only as a
/// door, so that a program behind a network passes the same checks as a fake.
pub trait Door: Send + Sync {
    /// The declarations of the operations.
    fn operations(&self) -> &'static [Operation];

    /// The operation with this full name, if the door has it.
    fn holds(&self, full_name: &str) -> Option<&'static Operation> {
        let mut all = self.operations().iter();
        all.find(|one| one.full_name == full_name)
    }

    /// Whether the door writes the record of a call of this operation that was answered. It
    /// does so in the transaction of the change; for every other call the program writes it.
    fn records_itself(&self, _: &Operation) -> bool {
        false
    }

    /// Carries out one operation. Refuses an unknown name, everything that
    /// [`Admitted::check`] refuses, and a field that the request does not know, before the
    /// module is asked.
    fn call(
        &self,
        call: &Call,
        operation: &str,
        request: Body,
    ) -> impl Future<Output = Result<Body, Halted>> + Send;

    /// Carries out an operation that [`Door::holds`] has named.
    fn call_held(
        &self,
        call: &Call,
        operation: &'static Operation,
        request: Body,
    ) -> impl Future<Output = Result<Body, Halted>> + Send {
        self.call(call, operation.name, request)
    }
}

/// The interface of a module with one of those that many modules have
/// ([`shared`](crate::shared)) beside it. An operation of the second is called by its full name,
/// because both can have one of the same name.
pub struct Beside<D, S>(pub D, pub S);

impl<D: Door, S: Door> Door for Beside<D, S> {
    fn operations(&self) -> &'static [Operation] {
        self.0.operations()
    }

    fn holds(&self, full_name: &str) -> Option<&'static Operation> {
        let second = self.1.holds(full_name);
        second.or_else(|| self.0.holds(full_name))
    }

    fn records_itself(&self, operation: &Operation) -> bool {
        if self.1.holds(operation.full_name).is_some() {
            self.1.records_itself(operation)
        } else {
            self.0.records_itself(operation)
        }
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        if let Some(one) = self.1.holds(operation) {
            return self.1.call_held(call, one, request).await;
        }
        match self.0.holds(operation) {
            Some(one) => self.0.call_held(call, one, request).await,
            None => self.0.call(call, operation, request).await,
        }
    }

    async fn call_held(
        &self,
        call: &Call,
        operation: &'static Operation,
        request: Body,
    ) -> Result<Body, Halted> {
        self.call(call, operation.full_name, request).await
    }
}

crate::module_errors! {
    /// What a person of a company learns at the door of every module (BUS-019).
    pub enum CompanyError(kit_errors::codes::business::Business) {
        /// No row of the rights of a company opens this operation for the person.
        RightMissing = RIGHT_MISSING, PermissionDenied, No;
    }
}

/// The refusal of a check; for a person of a company with the code of the missing right.
fn closed(operation: &Operation, call: &Call, refused: GeneralError) -> Halted {
    let company = |access: &Access| access.caller == Caller::Business;
    let caller = call.principal().caller();
    if caller == Caller::Business
        && operation.access.iter().any(company)
        && matches!(refused, GeneralError::NotAllowed)
    {
        return Halted::Refused(crate::Refused::of(CompanyError::RightMissing));
    }
    refused.into()
}

/// Checks the call and reads the request.
///
/// # Errors
/// What the check refuses, and `WLT-0002` for a request that cannot be read.
#[doc(hidden)]
pub fn enter<O: Declared>(call: &Call, request: Body) -> Result<(Admitted<O>, O::Request), Halted> {
    let admitted = Admitted::check(call).map_err(|refused| closed(O::OPERATION, call, refused))?;
    Ok((admitted, O::Request::read(request.into_value())?))
}

/// Writes the answer of a module.
#[doc(hidden)]
#[must_use]
pub fn leave<A: Wire>(answer: &A) -> Body {
    Body::new(answer.write())
}

/// The refusal of a name that no table holds, `WLT-0004`.
#[doc(hidden)]
#[must_use]
pub fn unknown_operation() -> Halted {
    kit_errors::GeneralError::NotFound.into()
}
