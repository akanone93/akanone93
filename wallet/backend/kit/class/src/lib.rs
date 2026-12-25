// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Types for personal, sensitive and secret values.
//!
//! A value in one of these types cannot become text for a log, a metric, a trace, an event, a
//! record or an error: the types have no `Debug`, no `Display` and no serialisation. A plain value
//! compiles in all of these places, a wrapped one in none:
//!
//! ```
//! // Verifies: ARC-091, SCR-161.
//! let phone = "+251900000000";
//! let line = format!("call from {phone}");
//! let line = format!("call from {phone:?}");
//! ```
//!
//! ```compile_fail
//! // Verifies: ARC-091, SCR-161.
//! // Example: ARC-091/a.
//! let phone = kit_class::Personal::new("+251900000000");
//! let line = format!("call from {phone}");
//! ```
//!
//! ```compile_fail
//! // Verifies: ARC-091, SCR-161.
//! // Example: ARC-091/a.
//! let phone = kit_class::Personal::new("+251900000000");
//! let line = format!("call from {phone:?}");
//! ```
//!
//! ```compile_fail,E0277
//! // Verifies: ARC-091, SCR-161.
//! let number = kit_class::Sensitive::new("471930582684");
//! let line = format!("document {number}");
//! ```
//!
//! ```compile_fail,E0277
//! // Verifies: ARC-091, SCR-161.
//! let number = kit_class::Sensitive::new("471930582684");
//! let line = format!("document {number:?}");
//! ```
//!
//! ```compile_fail,E0277
//! // Verifies: ARC-091, SCR-161.
//! let token = kit_class::Secret::new(String::from("made for a test"));
//! let line = format!("token {token}");
//! ```
//!
//! ```compile_fail,E0277
//! // Verifies: ARC-091, SCR-161.
//! let token = kit_class::Secret::new(String::from("made for a test"));
//! let line = format!("token {token:?}");
//! ```
//!
//! ```compile_fail,E0277
//! // Verifies: ARC-091, SCR-161.
//! let note = kit_class::FreeText::masking_card_numbers("for the shoes");
//! let line = format!("note {note}");
//! ```
//!
//! ```compile_fail,E0277
//! // Verifies: ARC-091, SCR-161.
//! let note = kit_class::FreeText::masking_card_numbers("for the shoes");
//! let line = format!("note {note:?}");
//! ```
//!
//! An event, a record or an error that holds such a value does not compile either:
//!
//! ```
//! // Verifies: ARC-091, SCR-161.
//! #[derive(Debug)]
//! struct Refusal {
//!     phone: String,
//! }
//! ```
//!
//! ```compile_fail
//! // Verifies: ARC-091, SCR-161.
//! #[derive(Debug)]
//! struct Refusal {
//!     phone: kit_class::Personal<String>,
//! }
//! ```
//!
//! ```
//! // Verifies: ARC-091, SCR-161.
//! fn write_event(content: impl serde::Serialize) {}
//! write_event("+251900000000");
//! ```
//!
//! ```compile_fail
//! // Verifies: ARC-091, SCR-161.
//! fn write_event(content: impl serde::Serialize) {}
//! write_event(kit_class::Personal::new("+251900000000"));
//! ```
//!
//! ```compile_fail,E0277
//! // Verifies: ARC-091, SCR-161.
//! fn write_event(content: impl serde::Serialize) {}
//! write_event(kit_class::Sensitive::new("471930582684"));
//! ```
//!
//! ```compile_fail,E0277
//! // Verifies: ARC-091, SCR-161.
//! fn write_event(content: impl serde::Serialize) {}
//! write_event(kit_class::FreeText::masking_card_numbers("for the shoes"));
//! ```
//!
//! ```compile_fail,E0277
//! // Verifies: ARC-091, SCR-161.
//! fn write_event(content: impl serde::Serialize) {}
//! write_event(kit_class::Secret::new(String::from("made for a test")));
//! ```
//!
//! A value leaves its wrapper only for a named purpose:
//!
//! ```
//! // Verifies: ARC-091.
//! use kit_class::{Personal, Purpose};
//!
//! enum PartyPurpose {
//!     SendMessage,
//! }
//!
//! impl Purpose for PartyPurpose {
//!     fn name(&self) -> &'static str {
//!         match self {
//!             Self::SendMessage => "send_message",
//!         }
//!     }
//! }
//!
//! let phone = Personal::new("+251900000000");
//! assert_eq!(phone.reveal_for(&PartyPurpose::SendMessage), &"+251900000000");
//! ```
//!
//! ```compile_fail
//! // Verifies: ARC-091.
//! let phone = kit_class::Personal::new("+251900000000");
//! let bare = phone.reveal_for("send_message");
//! ```
//!
//! ```compile_fail
//! // Verifies: ARC-091.
//! let phone = kit_class::Personal::new("+251900000000");
//! let bare: &str = phone.value;
//! ```

mod class;
mod free_text;
mod personal;
mod purpose;
mod secret;
mod sensitive;

pub use class::{Class, Classed};
pub use free_text::{CardNumberFound, FreeText};
pub use personal::Personal;
pub use purpose::Purpose;
pub use secret::Secret;
pub use sensitive::Sensitive;
