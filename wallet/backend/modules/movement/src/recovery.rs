// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The job that goes on with movements after a stop (MOV-060, MOV-061).

use core::time::Duration;

use kit_db::Context;
use kit_jobs::{Step, Stopping, repeat_until};

use crate::{Engine, Fault};

/// How old a movement must be before the job takes it: its own request had time to finish it.
pub const RESUME_AFTER: Duration = Duration::from_secs(5);
/// The pause between two runs. With [`RESUME_AFTER`] it stays far below the 30 s of MOV-061.
pub const RESUME_PAUSE: Duration = Duration::from_secs(5);
const PAGE: u16 = 100;

impl Engine {
    /// Goes on with open movements until the program ends. Any number of these jobs and of
    /// requests may run side by side: a movement is locked while one of them works on it, and
    /// only one that is still open is carried out. `context` gives a fresh context for each
    /// run, and `trouble` is told of a run that could not finish; its movements stay open.
    pub async fn recover<C, T>(self, stopping: Stopping, context: C, trouble: T)
    where
        C: Fn() -> Context + Send,
        T: Fn(&Fault) + Clone + Send,
    {
        let older = i64::try_from(RESUME_AFTER.as_millis()).unwrap_or(i64::MAX);
        repeat_until(stopping, RESUME_PAUSE, || {
            let (engine, trouble, mut ctx) = (self.clone(), trouble.clone(), context());
            async move {
                let before = engine.now().saturating_sub(older);
                if let Err(fault) = engine.resume(&mut ctx, before, PAGE).await {
                    trouble(&fault);
                }
                Step::Idle
            }
        })
        .await;
    }
}
