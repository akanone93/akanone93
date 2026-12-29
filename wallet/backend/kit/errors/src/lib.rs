// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The register of errors of all modules.
//!
//! The codes under [`codes`] are generated from the error tables of the documents. No other
//! code can be built, so an unregistered code does not compile.
//!
//! A module states code, class, advice and next step of each variant of its enumeration in
//! [`ModuleError::statement`], with a `match` without a catch-all arm:
//!
//! ```
//! use kit_errors::{Class, ModuleError, Retry, Statement, codes::movement::Movement};
//!
//! #[derive(Debug)]
//! enum Fault { Expired, Same }
//! impl std::fmt::Display for Fault {
//!     fn fmt(&self, _: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) }
//! }
//! impl std::error::Error for Fault {}
//! impl ModuleError for Fault {
//!     type Code = Movement;
//!     fn statement(&self) -> Statement<Movement> {
//!         match self {
//!             Fault::Expired => Statement {
//!                 code: Movement::QUOTE_EXPIRED,
//!                 class: Class::FailedPrecondition,
//!                 retry: Retry::NewIntention,
//!                 next_step: None,
//!             },
//!             Fault::Same => Statement {
//!                 code: Movement::SAME_ENDPOINT,
//!                 class: Class::InvalidArgument,
//!                 retry: Retry::No,
//!                 next_step: None,
//!             },
//!         }
//!     }
//! }
//! ```
//!
//! A new variant without a statement does not compile:
//!
//! ```compile_fail
//! # use kit_errors::{Class, ModuleError, Retry, Statement, codes::movement::Movement};
//! # #[derive(Debug)]
//! enum Fault { Expired, Same }
//! # impl std::fmt::Display for Fault {
//! #     fn fmt(&self, _: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) }
//! # }
//! # impl std::error::Error for Fault {}
//! # impl ModuleError for Fault {
//! #     type Code = Movement;
//! #     fn statement(&self) -> Statement<Movement> {
//! match self {
//!     Fault::Expired => Statement {
//!         code: Movement::QUOTE_EXPIRED,
//!         class: Class::FailedPrecondition,
//!         retry: Retry::NewIntention,
//!         next_step: None,
//!     },
//! }
//! #     }
//! # }
//! ```
//!
//! Nor does a statement that forgets the advice, the class or the next step:
//!
//! ```compile_fail
//! # use kit_errors::{Class, Statement, codes::movement::Movement};
//! let statement = Statement {
//!     code: Movement::QUOTE_EXPIRED,
//!     class: Class::FailedPrecondition,
//!     next_step: None,
//! };
//! ```
//!
//! A code cannot be made from a number:
//!
//! ```compile_fail
//! let code = kit_errors::Code::registered(9999, "MADE_UP");
//! ```
//!
//! A code takes exactly the values that the register lists for it, each with its type:
//!
//! ```
//! # use kit_errors::codes::identity::Identity;
//! let code = Identity::pin_wrong(2);
//! ```
//!
//! ```compile_fail
//! # use kit_errors::codes::guard::Guard;
//! let code = Guard::CONTENT_DIFFERS("signature of the permit");
//! ```
//!
//! The code for an unknown outcome does not fit into the statement of a refusal:
//!
//! ```compile_fail
//! # use kit_errors::{Class, Retry, Statement, codes::connectors::Connectors};
//! let statement: Statement<Connectors> = Statement {
//!     code: Connectors::OUTCOME_UNKNOWN,
//!     class: Class::DeadlineExceeded,
//!     retry: Retry::No,
//!     next_step: None,
//! };
//! ```
//!
//! An unknown outcome cannot be turned into a refusal:
//!
//! ```compile_fail
//! fn refuse(unresolved: kit_errors::Unresolved) -> kit_errors::Failure {
//!     kit_errors::Failure::internal(unresolved)
//! }
//! ```

mod class;
mod code;
pub mod codes;
mod failure;
mod general;
#[cfg(feature = "json")]
mod handed;
#[cfg(feature = "json")]
mod json;
mod names;
mod outcome;
mod outward;
mod statement;
mod value;

pub use class::Class;
pub use code::{Code, Registered, UnknownCode};
pub use failure::{Failure, WatchRecord};
pub use general::GeneralError;
#[cfg(feature = "json")]
pub use handed::Handed;
#[cfg(feature = "json")]
pub use json::{Received, ReceivedValue};
pub use names::Names;
pub use outcome::{Outcome, RecordId, ToRead, Unresolved};
pub use outward::{Advice, Outward};
pub use statement::{ModuleError, Retry, Statement};
pub use value::Value;
