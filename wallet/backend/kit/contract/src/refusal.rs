// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How an operation refuses.

use core::fmt;

use kit_errors::{Code, Failure, ModuleError};

use crate::{Misfit, Object, Wire};

/// The errors of a module, as [`module_errors!`](crate::module_errors) declares them.
pub trait ContractError: ModuleError {
    /// The code of every variant.
    fn codes() -> Vec<Code>;

    /// Builds the variant of a code from its values; nothing for a code of another module.
    ///
    /// # Errors
    /// The value that is missing, unknown or malformed.
    fn build(code: Code, values: Object) -> Result<Option<Self>, Misfit>;

    /// The values of the variant.
    fn details(&self) -> Object;
}

/// Why an operation was not carried out.
#[derive(Debug)]
pub enum Refusal<E> {
    /// An error of the module itself.
    Module(E),
    /// A general error, or one of a module below, passed on with its code.
    Passed(Failure),
}

impl<E> Refusal<E> {
    /// A refusal with a code that is not of this module, without values.
    #[must_use]
    pub fn passed(code: impl Into<Code>) -> Self {
        Self::Passed(Failure::new(code))
    }
}

impl<E: ModuleError> From<E> for Refusal<E> {
    fn from(error: E) -> Self {
        Self::Module(error)
    }
}

impl<E: ContractError> From<Refusal<E>> for Refused {
    fn from(refusal: Refusal<E>) -> Self {
        match refusal {
            Refusal::Module(error) => Self {
                details: error.details(),
                failure: error.into(),
            },
            Refusal::Passed(failure) => failure.into(),
        }
    }
}

/// A refusal as it leaves an interface that is called by name.
pub struct Refused {
    /// Code, advice and values for the text.
    pub failure: Failure,
    /// The values of the module's error in their JSON form.
    pub details: Object,
}

impl From<Failure> for Refused {
    fn from(failure: Failure) -> Self {
        Self {
            failure,
            details: Object::new(),
        }
    }
}

impl From<Misfit> for Refused {
    fn from(misfit: Misfit) -> Self {
        Failure::from(misfit).into()
    }
}

impl fmt::Debug for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.failure.fmt(f)
    }
}

/// Adds one value of an error.
#[doc(hidden)]
pub fn detail<T: Wire>(object: &mut Object, name: &'static str, value: &T) {
    if let serde_json::Value::Object(one) = crate::Writer::default().put(name, value).close() {
        object.extend(one);
    }
}

macro_rules! registers {
    ($($module:ident::$codes:ident)+) => {
        /// The registered code of a text `WLT-NNNN`, of whatever module; nothing for every other
        /// text.
        #[must_use]
        pub fn registered(text: &str) -> Option<Code> {
            let mut all = core::iter::empty()
                $(.chain(kit_errors::codes::$module::$codes::ALL.iter().map(|c| Code::from(*c))))+;
            all.find(|code| code.to_string() == text)
        }
    };
}

registers! {
    general::General ledger::Ledger wallets::Wallets movement::Movement
    pricing_limits::PricingLimits settlement::Settlement parties::Parties identity::Identity
    onboarding::Onboarding consent::Consent configuration::Configuration connectors::Connectors
    risk::Risk accounts::Accounts transfers::Transfers payments::Payments cards::Cards
    lending::Lending savings::Savings agents::Agents merchants::Merchants business::Business
    marketplace::Marketplace messages::Messages support::Support insights::Insights trust::Trust
    reach::Reach operations::Operations reporting::Reporting migration::Migration guard::Guard
    watch::Watch staff::Staff
}
