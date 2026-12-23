// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The register of errors of all modules.
//!
//! The codes under [`codes`] are generated from the error tables of the documents. No other
//! code can be built, so an unregistered code does not compile.
//!
//! A module maps each variant of its enumeration to a code in [`ModuleError::code`], with a
//! `match` without a catch-all arm. A new variant without a code does not compile:
//!
//! ```compile_fail
//! use kit_errors::{ModuleError, codes::general::General};
//!
//! #[derive(Debug)]
//! enum Fault { Missing, Late }
//! impl std::fmt::Display for Fault {
//!     fn fmt(&self, _: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) }
//! }
//! impl std::error::Error for Fault {}
//! impl ModuleError for Fault {
//!     type Code = General;
//!     fn code(&self) -> General {
//!         match self { Fault::Missing => General::NOT_FOUND }
//!     }
//! }
//! ```
//!
//! A code cannot be made from a number:
//!
//! ```compile_fail
//! let code = kit_errors::Code::registered(9999, "MADE_UP");
//! ```

mod code;
pub mod codes;
mod failure;
mod outcome;
mod outward;

pub use code::Code;
pub use failure::{Currency, Failure, ModuleError, Retry, Value};
pub use outcome::{Outcome, Unresolved};
pub use outward::Outward;
