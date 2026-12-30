// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The work that the ledger does by itself. All of it follows from what is stored, so it is a
//! repeated step and needs no job of its own; several instances may run it at once.

use core::time::Duration;

use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};
use kit_ids::BusinessDate;
use kit_jobs::{Step, Stopping, repeat_until};

use crate::{Fault, Ledger, LedgerProofKind, Watch};

/// How many holds one step ends.
const HOLDS: u16 = 500;

/// One kind of work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duty {
    /// Puts waiting lines of busy accounts into their balances.
    RollUp,
    /// Ends holds whose time has passed.
    SweepHolds,
    /// Opens the business day that is due (`LED-081`).
    TurnDay,
    /// Closes the days that are closing.
    CloseDays,
    /// Seals waiting journals (`LED-070`).
    Seal,
    /// Hands the root to the watch (`LED-072`).
    HandRoot,
    /// Runs the proofs that wait.
    RunProofs,
    /// Starts a partial proof every `ledger.proofInterval` (`LED-062`).
    PartialProof,
}

/// What needs the attention of somebody.
#[derive(Debug)]
pub enum Alarm {
    /// A step did not do its work; it is tried again.
    Fault(Duty, Fault),
    /// A journal has waited for its block for more than 15 minutes.
    SealLate,
    /// A root has waited for the watch for more than 15 minutes.
    RootLate,
    /// A proof has found differences: the highest level.
    ProofFailed(u64),
    /// A day stays closing.
    DayNotClosed(BusinessDate),
}

impl Duty {
    /// Every duty; a part runs each of them.
    pub const ALL: [Self; 8] = [
        Self::RollUp,
        Self::SweepHolds,
        Self::TurnDay,
        Self::CloseDays,
        Self::Seal,
        Self::HandRoot,
        Self::RunProofs,
        Self::PartialProof,
    ];
}

impl Ledger {
    fn pause(&self, duty: Duty) -> Duration {
        match duty {
            Duty::RollUp | Duty::TurnDay | Duty::Seal | Duty::RunProofs => Duration::from_secs(1),
            Duty::SweepHolds | Duty::CloseDays => Duration::from_secs(5),
            Duty::HandRoot => Duration::from_mins(1),
            Duty::PartialProof => Duration::from_secs(u64::from(self.settings().proof_interval())),
        }
    }

    /// Repeats one duty until the program stops. `context` gives a new context with a deadline
    /// for every step.
    pub async fn keep<C, T>(
        self,
        duty: Duty,
        stopping: Stopping,
        context: C,
        watch: &dyn Watch,
        alarm: T,
    ) where
        C: Fn() -> Context,
        T: Fn(Alarm),
    {
        let pause = self.pause(duty);
        let (ledger, alarm) = (&self, &alarm);
        repeat_until(stopping, pause, || {
            let mut ctx = context();
            async move {
                ledger
                    .step(duty, &mut ctx, watch, alarm)
                    .await
                    .unwrap_or_else(|fault| {
                        alarm(Alarm::Fault(duty, fault));
                        Step::Idle
                    })
            }
        })
        .await;
    }

    /// One step of a duty.
    ///
    /// # Errors
    /// Those of the work. What it had completed stays.
    pub async fn step(
        &self,
        duty: Duty,
        ctx: &mut Context,
        watch: &dyn Watch,
        alarm: &impl Fn(Alarm),
    ) -> Result<Step, Fault> {
        match duty {
            Duty::RollUp => {
                let boundary = Boundary::new("ledger.Step", "store2", Moment::BeforeChange);
                self.boundaries.step_boundary(boundary);
                ctx.transaction_boxed(Cause::job("ledger.RollUp"), |tx| {
                    Box::pin(self.roll_up(tx, None))
                })
                .await?;
            }
            Duty::SweepHolds => return self.sweep_step(ctx).await,
            Duty::TurnDay => return self.turn_step(ctx).await,
            Duty::CloseDays => {
                let retry = self.pause(Duty::PartialProof);
                for day in self.close_days(ctx, retry).await? {
                    alarm(Alarm::DayNotClosed(day));
                }
            }
            Duty::Seal => {
                let sealed = self.seal_next(ctx).await;
                if self.seal_delay(ctx).await?.seal {
                    alarm(Alarm::SealLate);
                }
                if sealed? > 0 {
                    return Ok(Step::Busy);
                }
            }
            Duty::HandRoot => {
                let handed = self.hand_roots(ctx, watch).await;
                if self.seal_delay(ctx).await?.root {
                    alarm(Alarm::RootLate);
                }
                handed?;
            }
            Duty::RunProofs => {
                for number in self.check_waiting_proofs(ctx).await? {
                    alarm(Alarm::ProofFailed(number));
                }
            }
            Duty::PartialProof => {
                let boundary = Boundary::new("ledger.Step", "store", Moment::BeforeChange);
                self.boundaries.step_boundary(boundary);
                ctx.transaction_boxed(Cause::job("ledger.PartialProof"), |tx| {
                    Box::pin(self.start_proof(tx, LedgerProofKind::Partial, None, None))
                })
                .await?;
            }
        }
        Ok(Step::Idle)
    }

    async fn sweep_step(&self, ctx: &mut Context) -> Result<Step, Fault> {
        let boundary = Boundary::new("ledger.SweepStep", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let swept = ctx
            .transaction_boxed(Cause::job("ledger.SweepHolds"), |tx| {
                Box::pin(self.sweep_holds(tx, HOLDS))
            })
            .await?;
        // A full batch says that more may wait.
        Ok(if swept == usize::from(HOLDS) {
            Step::Busy
        } else {
            Step::Idle
        })
    }

    /// Opens one day, so that no day is left out; busy while more are due.
    async fn turn_step(&self, ctx: &mut Context) -> Result<Step, Fault> {
        let due = ctx.read_boxed(|rx| Box::pin(self.due_day(rx))).await?;
        let boundary = Boundary::new("ledger.TurnStep", "store", Moment::BeforeChange);
        self.boundaries.step_boundary(boundary);
        let opened = ctx
            .transaction_boxed(Cause::job("ledger.TurnDay"), |tx| {
                Box::pin(self.turn_day(tx, due))
            })
            .await?;
        Ok(opened.map_or(Step::Idle, |_| Step::Busy))
    }
}
