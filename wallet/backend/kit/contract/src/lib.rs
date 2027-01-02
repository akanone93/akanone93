// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the interfaces of all modules have in common.
//!
//! The generator `contract-gen` writes the types, the trait and the declarations of a module
//! from its `.proto` file and its document. Here stand the parts these use:
//!
//! - [`Wire`]: reading and writing a message in its JSON form, refusing what is not known;
//! - [`Principal`], [`Call`], [`Operation`]: who calls what, with which [`Evidence`];
//! - [`Admitted`]: the proof that a call was checked, which every operation takes;
//! - [`Refusal`] and [`Halt`]: how an operation ends without an answer;
//! - [`Store`] and [`CommitWith`]: the database that an implementation needs from its caller,
//!   and the changes that become final with its answer;
//! - [`shared`]: the interfaces that many modules implement;
//! - [`Door`]: an interface that is called by name with JSON, for suites and plain HTTP.

mod acts;
mod admitted;
mod call;
mod caller;
mod calls;
mod door;
mod event;
mod evidence;
mod halt;
mod handed;
mod macros;
mod modules;
mod operation;
#[cfg(feature = "database")]
mod personal;
mod program_order;
mod refusal;
#[doc(hidden)]
pub mod registry;
#[cfg(any(feature = "suite", feature = "fake"))]
mod samples;
#[cfg(feature = "fake")]
mod script;
pub mod shared;
mod shared_messages;
mod signing;
mod store;
#[cfg(feature = "database")]
pub mod stored;
#[cfg(feature = "database")]
pub use personal::{PartAnswer, PartFile, PersonalData, PersonalParts, request_row};
#[cfg(feature = "suite")]
pub mod suite;
#[cfg(any(feature = "suite", feature = "fake"))]
pub mod testing;
mod text;
mod values;
mod wire;

pub use acts::{ACTS, PAYMENT, PAYMENTS};
pub use admitted::{Admitted, Declared, Scope};
pub use call::{Call, Device, Principal};
pub use caller::{Caller, Channel};
pub use calls::{CALLS, NAMED_PASSES};
#[doc(hidden)]
pub use door::unknown_operation;
pub use door::{Beside, Body, CompanyError, Door, enter, leave};
pub use event::EventSet;
pub use evidence::{ActingFor, Approved, Evidence, KeptApproval, Session, Signed, Strength};
pub use halt::{Halt, Halted, settle};
pub use handed::StaffSigned;
pub use kit_errors::Names;
pub use modules::Module;
pub use operation::{Access, Approval, Assurance, Effect, Heavier, Operation};
pub use program_order::{LONGEST_ORDER, ProgramOrder};
#[doc(hidden)]
pub use refusal::detail;
pub use refusal::{ContractError, NoError, Refusal, Refused, registered};
#[cfg(feature = "fake")]
pub use script::{Script, ScriptFault};
pub use serde_json::Value;
pub use shared_messages::{Confirmation, ConfirmationMethod, FileHead, FilePart};
pub use signing::{PLAIN_MEMBERS, SIGNING, SIGNING_ALONE, STOPPING};
#[cfg(feature = "fake")]
pub use store::Commits;
#[cfg(feature = "database")]
pub use store::DbStore;
pub use store::{CommitWith, NoStore, Store};
#[cfg(feature = "database")]
pub use stored::{Host, Undone};
pub use text::{
    Base64, Code, Country, Decimal, Duration, EntityRef, Hash, Language, Malformed, Masked,
    PartContent, PersonalNote, PersonalText, SessionToken, Token, UuidText, WebAddress,
};
pub use values::ENTITY_IDS;
pub use wire::{Fields, MAX_ITEMS, Misfit, Object, Reading, Rule, Wire, Writer};
#[doc(hidden)]
pub use wire::{chosen, is_field};
