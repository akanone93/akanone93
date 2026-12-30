// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The job that goes on with movements after a stop (MOV-060, MOV-061).

use core::time::Duration;

use kit_db::{Cause, Context};
use kit_ids::MovementId;
use kit_jobs::{Step, Stopping, repeat_until};

use crate::engine::row;
use crate::queries::Open;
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

impl Engine {
    /// Carries out every movement that was stored at or before `before_ms` and is still
    /// `received`, as after a crash (MOV-061), `page` at a time, the oldest first. A movement
    /// that fails does not stop those behind it. Answers how many were carried out.
    ///
    /// # Errors
    /// The first failure, after all were tried; a failed movement stays for the next run.
    pub async fn resume(
        &self,
        ctx: &mut Context,
        before_ms: i64,
        page: u16,
    ) -> Result<usize, Fault> {
        let mut first = self.expire(ctx, page).await.err();
        first = first.or(self.tell_guard(ctx, page).await.err());
        first = first.or(Box::pin(self.run_containers(ctx, page)).await.err());
        let (mut after, mut last, mut done) = (i64::MIN, row([0; 16]), 0_usize);
        loop {
            let asked = (before_ms, i64::from(page.max(1)), after, last);
            let open = ctx.read_boxed(|rx| Box::pin(rx.all::<Open>(asked))).await?;
            let Some(&(id, created)) = open.last() else {
                break;
            };
            (after, last) = (created, id);
            for (id, _) in open {
                let id =
                    MovementId::from_bytes(*id.as_bytes()).map_err(|_| Fault::Damaged("movement"));
                let carried = match id {
                    Ok(id) => {
                        let job = Cause::job("movement.Resume");
                        self.carry_out(ctx, id, job, None).await
                    }
                    Err(fault) => Err(fault),
                };
                match carried {
                    Ok(()) => done = done.saturating_add(1),
                    Err(fault) => first = first.or(Some(fault)),
                }
            }
        }
        first = first.or(Box::pin(self.carry_arrivals(ctx, before_ms, page))
            .await
            .err());
        first = first.or(Box::pin(self.send_due(ctx, page)).await.err());
        first = first.or(Box::pin(self.serve_due(ctx, page)).await.err());
        first = first.or(Box::pin(self.end_claims(ctx, page)).await.err());
        first = first.or(self.tell_exceptions(ctx, page).await.err());
        first.map_or(Ok(done), Err)
    }
}
