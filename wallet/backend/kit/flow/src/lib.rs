// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Work that needs several parts: a module stores what it is about to ask for, asks again until
//! an answer arrives, and completes its record once.
//!
//! A step is a job of `kit_jobs` whose attempts have no end, so it is carried out by one program
//! at a time and survives every stop. A module
//!
//! 1. stores it with [`begin`] in the transaction of its own change, then asks the part;
//! 2. implements `kit_jobs::Job` with [`Step::plan`]: read [`Open::of`] the task, ask the part
//!    for the result under [`Open::key`]; if the part has never seen the key, send the same
//!    content again after [`Open::carries`] confirmed it; if there is no final answer, return
//!    [`still_open`];
//! 3. completes its record, in the job and in the receiver of an event alike, only in a
//!    transaction in which [`end`] has answered `true`. Call [`end`] before the record is
//!    locked, so that both paths lock in the same order.
//!
//! A step that has ended is kept for 7 days. After that its key is free, so the state of the
//! record has to say whether the step may begin.
//!
//! Each module declares its states that wait for another part ([`WaitingState`]) and compares
//! its records with their movements each business day ([`compare`]).

mod boundary;
mod compare;
mod round;
mod settings;
mod step;
mod waiting;

pub use boundary::{Boundaries, Boundary, Moment};
#[cfg(feature = "crash")]
pub use boundary::{StopAt, Watch};
pub use compare::{Difference, Finding, MovementView, RecordView, compare, list_for_staff};
pub use round::Round;
pub use settings::Settings;
pub use step::{Begun, Open, Step, begin, end, still_open};
pub use waiting::{Ends, WaitingState, check_register};
