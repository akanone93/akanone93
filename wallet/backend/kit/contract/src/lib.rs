// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the interfaces of all modules have in common.
//!
//! The generator `contract-gen` writes the types, the trait and the table of operations of a
//! module from its `.proto` file and its document. Here stand the parts these use:
//!
//! - [`Wire`]: reading and writing a message in its JSON form, refusing what is not known;
//! - [`Call`], [`Operation`]: who calls what, and what is refused before a module is asked;
//! - [`Refusal`]: the errors of a module beside the general ones;
//! - [`Door`]: an interface that is called by name with JSON, for suites and plain HTTP.

mod call;
mod door;
mod event;
mod macros;
mod operation;
mod refusal;
#[cfg(any(feature = "suite", feature = "fake"))]
mod samples;
#[cfg(feature = "fake")]
mod script;
#[cfg(feature = "suite")]
pub mod suite;
mod text;
mod wire;

/// The parts of `kit-errors` that the macros name.
#[doc(hidden)]
pub mod registry {
    pub use kit_errors::{Code, ModuleError, Value};
}

pub use call::{Call, Caller, Principal};
pub use door::{Door, through};
pub use event::EventSet;
pub use operation::{Access, Approval, Assurance, Operation};
#[doc(hidden)]
pub use refusal::detail;
pub use refusal::{ContractError, Refusal, Refused, registered};
#[cfg(feature = "fake")]
pub use script::{Script, ScriptFault};
pub use serde_json::Value;
pub use text::{
    Base64, Code, Country, Decimal, Duration, EntityRef, Hash, Language, PersonalText, Token,
    UuidText, WebAddress,
};
pub use wire::{ENTITY_IDS, Fields, MAX_ITEMS, Misfit, Object, Rule, Wire, Writer};
#[doc(hidden)]
pub use wire::{chosen, is_field};
