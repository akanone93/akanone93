// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One step: recorded with its key, permitted, sent and stored, and asked for after a lost
//! answer (WAL-024, WAL-028).

use kit_db::{Cause, Context, DbError, RowId, Tx, Work};
use kit_flow::{Boundary, Moment};
use kit_ids::Instant;

use super::{
    Connected, Enquiry, ExitInstruction, ExitPermit, RemoteAnswer, RemoteBalance, RemoteChange,
};
use crate::Fault;
use crate::queries::{NoteBalance, StepMove, StepRecord};

pub(crate) const FLOW: &str = "wallet.Connected";

/// What is known about a step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Carried out; the answer is there when it came now.
    Done(Option<RemoteAnswer>),
    /// The provider has refused; it has changed nothing.
    Refused,
    /// The guard has refused: nothing was sent.
    Denied,
    /// Nobody knows yet. What is reserved stays reserved.
    Unknown,
}

/// One step of a subject.
pub(crate) struct Step {
    pub(crate) subject: RowId,
    pub(crate) no: i32,
    pub(crate) operation: &'static str,
    /// Everything that the call is made of: a repeat with other content is refused.
    pub(crate) content: String,
}

/// A step as recorded.
pub(crate) struct Recorded {
    pub(crate) key: String,
    pub(crate) state: String,
}

impl Connected {
    /// One transaction of the flow.
    pub(crate) async fn commit<T: Send>(
        &self,
        ctx: &mut Context,
        step: &'static str,
        work: impl for<'t> FnMut(&'t mut Tx<'_>) -> Work<'t, T, Fault> + Send,
    ) -> Result<T, Fault> {
        self.boundaries
            .step_boundary(Boundary::new(FLOW, step, Moment::BeforeChange));
        let done = ctx.transaction_boxed(Cause::operation(FLOW), work).await?;
        self.boundaries
            .step_boundary(Boundary::new(FLOW, step, Moment::AfterChange));
        Ok(done)
    }

    pub(crate) async fn record(&self, tx: &mut Tx<'_>, step: &Step) -> Result<Recorded, Fault> {
        let mut key = [0; 16];
        self.wallets.random.fill(&mut key);
        let params = (
            step.subject,
            step.no,
            RowId::new(key),
            step.operation,
            step.content.as_str(),
        );
        let row = tx.optional::<StepRecord>(params).await?;
        let (outcome, key, state, _, _) = row.ok_or(Fault::Damaged("step"))?;
        if outcome != "same" {
            return Err(Fault::invalid("key"));
        }
        let key = crate::moved::uuid_text(&key)?.to_string();
        Ok(Recorded { key, state })
    }

    pub(crate) async fn mark(
        tx: &mut Tx<'_>,
        step: (RowId, i32),
        to: &str,
        permit: Option<[u8; 32]>,
        done: Option<(&str, Instant)>,
    ) -> Result<(), Fault> {
        let permit = permit.as_ref().map(<[u8; 32]>::as_slice);
        let (reference, booked) =
            done.map_or((None, None), |(r, at)| (Some(r), Some(at.unix_millis())));
        let params = (step.0, step.1, to, permit, reference, booked);
        match tx.optional::<StepMove>(params).await? {
            Some((word,)) if word == "done" => Ok(()),
            // Another run of the same movement has been faster.
            _ => Err(Fault::Database(DbError::Contention)),
        }
    }

    pub(crate) async fn keep_balances(
        tx: &mut Tx<'_>,
        balances: &[(RowId, RemoteBalance)],
        now: Instant,
    ) -> Result<Vec<RowId>, Fault> {
        let mut changed = Vec::new();
        for (wallet, balance) in balances {
            let params = (
                *wallet,
                balance.booked.currency().code(),
                balance.booked.minor_units(),
                balance.available.minor_units(),
                balance.as_of.unix_millis(),
                now.unix_millis(),
            );
            if tx.optional::<NoteBalance>(params).await? == Some((true,)) {
                changed.push(*wallet);
            }
        }
        Ok(changed)
    }

    async fn settle(
        &self,
        ctx: &mut Context,
        step: &Step,
        to: &'static str,
        permit: Option<[u8; 32]>,
        done: Option<(String, Instant)>,
    ) -> Result<(), Fault> {
        let at = (step.subject, step.no);
        self.commit(ctx, to, move |tx| {
            let done = done.clone();
            Box::pin(async move {
                let done = done.as_ref().map(|(r, at)| (r.as_str(), *at));
                Self::mark(tx, at, to, permit, done).await
            })
        })
        .await
    }

    /// The answer is stored by the caller together with what follows from it, through
    /// [`finish_step`](Self::finish_step).
    async fn answered(
        &self,
        ctx: &mut Context,
        step: &Step,
        answer: RemoteAnswer,
    ) -> Result<Outcome, Fault> {
        match answer {
            RemoteAnswer::Refused => {
                self.settle(ctx, step, "refused", None, None).await?;
                Ok(Outcome::Refused)
            }
            done @ RemoteAnswer::Done { .. } => Ok(Outcome::Done(Some(done))),
        }
    }

    /// Stores that a step is done, in the transaction of what follows from it.
    pub(crate) async fn finish_step(
        tx: &mut Tx<'_>,
        step: (RowId, i32),
        answer: &RemoteAnswer,
    ) -> Result<(), Fault> {
        let RemoteAnswer::Done {
            reference,
            booked_at,
            ..
        } = answer
        else {
            return Err(Fault::Damaged("answer"));
        };
        Self::mark(tx, step, "done", None, Some((reference, *booked_at))).await
    }

    /// Records, permits, sends. After a lost answer the provider is asked with the same key,
    /// and only when it certainly knows nothing is the same key sent again.
    pub(crate) async fn drive(
        &self,
        ctx: &mut Context,
        step: &Step,
        change: &RemoteChange,
        exit: Option<&ExitInstruction>,
    ) -> Result<Outcome, Fault> {
        let (subject, no, operation) = (step.subject, step.no, step.operation);
        let content = step.content.clone();
        let service = self.clone();
        let recorded = self
            .commit(ctx, "record", move |tx| {
                let step = Step {
                    subject,
                    no,
                    operation,
                    content: content.clone(),
                };
                let service = service.clone();
                Box::pin(async move { service.record(tx, &step).await })
            })
            .await?;
        match recorded.state.as_str() {
            "done" => return Ok(Outcome::Done(None)),
            "refused" => return Ok(Outcome::Refused),
            "denied" => return Ok(Outcome::Denied),
            "recorded" => {
                let permit = match exit {
                    None => None,
                    Some(instruction) => {
                        self.boundaries.step_boundary(Boundary::new(
                            FLOW,
                            "permit",
                            Moment::BeforePermit,
                        ));
                        let permit = self.exit.permit(instruction).await;
                        self.boundaries.step_boundary(Boundary::new(
                            FLOW,
                            "permit",
                            Moment::AfterPermit,
                        ));
                        match permit {
                            ExitPermit::Given(hash) => Some(hash),
                            ExitPermit::Refused => {
                                self.settle(ctx, step, "refused", None, None).await?;
                                return Ok(Outcome::Denied);
                            }
                            ExitPermit::Unknown => return Ok(Outcome::Unknown),
                        }
                    }
                };
                self.settle(ctx, step, "sent", permit, None).await?;
            }
            _ => {
                self.boundaries.step_boundary(Boundary::new(
                    FLOW,
                    "enquire",
                    Moment::BeforeSending,
                ));
                match self.bank.posting(&recorded.key).await {
                    None => return Ok(Outcome::Unknown),
                    Some(Enquiry::Answered(answer)) => {
                        return self.answered(ctx, step, answer).await;
                    }
                    Some(Enquiry::NotKnown) => {}
                }
            }
        }
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "send", Moment::BeforeSending));
        let answer = self.bank.send(&recorded.key, change).await;
        self.boundaries
            .step_boundary(Boundary::new(FLOW, "send", Moment::BeforeStoring));
        if let Some(answer) = answer {
            self.answered(ctx, step, answer).await
        } else {
            self.settle(ctx, step, "unknown", None, None).await?;
            Ok(Outcome::Unknown)
        }
    }
}
