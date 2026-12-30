// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Changed inputs for every reader of outside data (`wallet/docs/testing.md` §10.3, `VER-092`)
//! outside `proofs` and `guard`. A reader may refuse an input; it may not end the program, run
//! without end, grow past the limit of memory or read what it has written as something else.
//!
//! The same seed gives the same inputs. What fails is kept in `found/<target>/` and played by
//! every later run of the tests.

mod change;
mod files;
mod run;
mod targets;
mod texts;
mod wires;

pub use change::Changer;
pub use run::{Limits, Report, play, run};
pub use targets::{Target, targets};
