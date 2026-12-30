// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Durable jobs: work that a module does later, or that must be done once however many
//! instances run.
//!
//! A module describes a job with a [`Plan`] and does it in an implementation of [`Job`]. It adds
//! one inside the transaction of the change that asks for it:
//!
//! ```text
//! kit_jobs::add(tx, Cards, &ORDER_CARD, card.id(), &[], At(now)).await?;
//! ```
//!
//! The part runs [`Runner::run_next`] in several tasks of [`Tasks`]. A job may run twice, for
//! example when its program ends in the middle, so its work and [`Task::finish`] stand in one
//! transaction: only the present holder can complete it.

mod add;
mod failed;
mod plan;
mod queries;
mod runner;
mod task;
mod tasks;

pub use add::{add, find, report, report_all, settle, touch};
pub use failed::{FailedJob, failed, repeat, repeat_all};
pub use plan::Plan;
pub use queries::shared_checks;
pub use runner::{Job, Ran, Runner, Running, Trouble};
pub use task::Task;
pub use tasks::{Ended, Step, Stopping, Tasks, repeat_until};
