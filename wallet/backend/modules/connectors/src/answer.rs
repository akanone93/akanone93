// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What comes back: it is awaited without a transaction (`CNX-031`), judged into one class
//! (`CNX-013`), proven where money moves (`CNX-023`) and stored.

use core::time::Duration;

use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use proofs::{SeenResult, Word};
use serde_json::json;
use tokio::sync::oneshot;

use crate::classify::{After, Before, after, judged};
use crate::decode::unhex;
use crate::fault::Fault;
use crate::module::ConnectorModule;
use crate::outside::{Alarm, Later, Reply};
use crate::queries::{AnswerAttempt, Settle};
use crate::records::{Call, Facts, facts, locked};
use crate::registry::OperationKind;
use crate::send::{later_by, millis, permit_refused};
use crate::{
    ConnectorAnswerClass as Class, ConnectorCallState as State, ConnectorDetail as Detail,
};

/// Adds the reason of an external code to the change of a call.
fn with_reason(update: String, reason: Option<String>) -> Result<String, Fault> {
    let Some(reason) = reason else {
        return Ok(update);
    };
    let mut update: serde_json::Value =
        serde_json::from_str(&update).map_err(|_| Fault::Damaged)?;
    let map = update.as_object_mut().ok_or(Fault::Damaged)?;
    map.insert("reason".to_owned(), reason.into());
    Ok(update.to_string())
}

/// The time that the part waits for a late answer before it assigns the class itself.
const GRACE: Duration = Duration::from_millis(500);
/// How long a late answer is still awaited and used.
const LATE: Duration = Duration::from_secs(120);
/// What an attempt has brought.
#[derive(Clone)]
pub(crate) enum Outcome {
    /// The answer, or `None` if the connection broke or nothing could be read.
    Answer(Option<Reply>),
    /// Nothing came in time.
    Silence,
}

/// Which attempt is settled.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sent {
    pub(crate) call: RowId,
    pub(crate) enquiry: bool,
    pub(crate) number: i32,
}

/// What must be alerted once the transaction has committed.
type Alerts = Vec<Alarm>;

/// The class and detail that an answer counts as.
type Verdict = (Class, Option<Detail>);

impl ConnectorModule {
    /// Sends in a task that is kept by the module, waits for the answer and settles it. A late
    /// answer is settled by the task when it comes (`CNX-030`).
    pub(crate) async fn await_answer<F>(
        &self,
        ctx: &mut Context,
        sent: Sent,
        work: F,
        timeout: Duration,
    ) -> Result<(Class, Option<Reply>), Fault>
    where
        F: Future<Output = Option<Reply>> + Send + 'static,
    {
        let (answer, mut waiting) = oneshot::channel();
        let module = self.clone();
        self.keep(async move {
            let reply = tokio::time::timeout(LATE, work).await.ok().flatten();
            let boundary = Boundary::new("connector.AwaitAnswer", "store", Moment::BeforeStoring);
            module.0.boundaries.step_boundary(boundary);
            if let Err(unwanted) = answer.send(reply)
                && unwanted.is_some()
            {
                let mut ctx = module.ports().context();
                // If it is not stored, the call stays unknown and is enquired.
                drop(
                    module
                        .settle(&mut ctx, sent, Outcome::Answer(unwanted))
                        .await,
                );
            }
        });
        let waited = tokio::time::timeout(timeout.saturating_add(GRACE), &mut waiting).await;
        let outcome = if let Ok(answered) = waited {
            Outcome::Answer(answered.ok().flatten())
        } else {
            // What arrived in this very moment is still taken; later ones go to the task.
            waiting.close();
            waiting.try_recv().map_or(Outcome::Silence, Outcome::Answer)
        };
        let class = self.settle(ctx, sent, outcome.clone()).await?;
        match outcome {
            Outcome::Answer(reply) => Ok((class, reply)),
            Outcome::Silence => Ok((class, None)),
        }
    }

    /// Settles the attempt of a reading, which has no call.
    pub(crate) async fn read_answered(
        &self,
        ctx: &mut Context,
        (connector, operation): (&str, &str),
        id: RowId,
        number: i32,
        reply: Option<&Reply>,
    ) -> Result<(Class, Option<Detail>), Fault> {
        let limit = self.ports().settings().answer_bytes;
        let verdict = judged(reply, OperationKind::Reading, false, limit);
        let at = millis(self.0.clock.now());
        let detail = verdict.1.map(Detail::code);
        let failed = verdict.1.is_some_and(counts_as_failure);
        let connector = connector.to_owned();
        let code = reply
            .and_then(|r| r.external_code.clone())
            .filter(|_| verdict.0 == Class::Refused);
        let boundary = Boundary::new("connector.ReadAnswered", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.Settle"), |tx| {
            let (connector, code) = (&connector, code.as_deref());
            Box::pin(async move {
                let row = (id, "read", number, at, verdict.0.code(), detail, failed);
                tx.run::<AnswerAttempt>(row).await?;
                Self::record_answer(tx, (id, "read", number), reply).await?;
                if let Some(code) = code {
                    self.reason_of(tx, (connector, operation), code).await?;
                }
                Ok::<_, Fault>(())
            })
        });
        done.await?;
        Ok(verdict)
    }

    /// Stores class, state and statement of an attempt in one transaction.
    pub(crate) fn settle<'a>(
        &'a self,
        ctx: &'a mut Context,
        sent: Sent,
        outcome: Outcome,
    ) -> Later<'a, Result<Class, Fault>> {
        Box::pin(async move {
            let outcome = &outcome;
            let boundary = Boundary::new("connector.Settle", "store", Moment::BeforeChange);
            self.0.boundaries.step_boundary(boundary);
            let done = ctx.transaction_boxed(Cause::operation("connector.Settle"), |tx| {
                Box::pin(async move { self.settle_in(tx, sent, outcome).await })
            });
            let (class, connector, alerts) = done.await?;
            for alarm in alerts {
                self.ports().alarm(&connector, alarm);
            }
            Ok(class)
        })
    }

    async fn settle_in(
        &self,
        tx: &mut Tx<'_>,
        sent: Sent,
        outcome: &Outcome,
    ) -> Result<(Class, String, Alerts), Fault> {
        let call = locked(tx, sent.call).await?.ok_or(Fault::Damaged)?;
        let connector = call.json.text("connector_id")?;
        let found = facts(tx, &connector, &call.json.text("operation")?).await?;
        let now = self.0.clock.now();
        let mut alerts = Alerts::new();
        let reply = match outcome {
            Outcome::Answer(reply) => reply.as_ref(),
            Outcome::Silence => None,
        };
        let (verdict, statement) = self.verdict(&call, &found, sent, outcome, &mut alerts)?;
        if verdict.1 == Some(Detail::PermitInvalid) {
            permit_refused(tx, &call).await?;
            alerts.push(Alarm::PermitRefused);
        }
        // A refused credential closes the connector at once (`CNX-073`).
        if verdict.1 == Some(Detail::AuthenticationFailed) {
            self.close_for_credential(tx, &connector).await?;
            alerts.push(Alarm::CredentialRefused);
        }
        let before = Before {
            state: call.state,
            stored: call.json.text("mode")? == "stored",
            value: found.kind == OperationKind::Value,
            overdue: call.json.instant("expected_by").is_some_and(|at| at < now),
        };
        let repeat = reply.is_some_and(|r| r.repeat_useful);
        let next = after(before, sent.enquiry, verdict, repeat);
        if matches!(next, After::Contradicts(_)) {
            alerts.push(Alarm::Contradiction);
        }
        let proven = matches!(verdict.0, Class::Done | Class::Refused);
        let code = reply
            .and_then(|r| r.external_code.as_deref())
            .filter(|_| proven);
        let reason = match code {
            Some(code) => {
                let operation = call.json.text("operation")?;
                Some(self.reason_of(tx, (&connector, &operation), code).await?)
            }
            None => None,
        };
        let update = self.update(
            &call,
            &found,
            sent,
            next,
            verdict,
            reply,
            statement.as_deref(),
        )?;
        let update = with_reason(update, reason)?;
        tx.run::<Settle>((sent.call, &update)).await?;
        let kind = if sent.enquiry { "enquiry" } else { "request" };
        let detail = verdict.1.map(Detail::code);
        let failed = verdict.1.is_some_and(counts_as_failure);
        let at = millis(now);
        let row = (
            sent.call,
            kind,
            sent.number,
            at,
            verdict.0.code(),
            detail,
            failed,
        );
        tx.run::<AnswerAttempt>(row).await?;
        Self::record_answer(tx, (sent.call, kind, sent.number), reply).await?;
        if !sent.enquiry {
            // A delivery counts for its target alone, so that a slow one stops no other.
            let scope = match call.json.optional("target_ref") {
                Some(target) => format!("target:{target}"),
                None => call.json.text("operation")?,
            };
            self.tally(tx, &connector, &scope, failed, &found).await?;
        }
        Ok((verdict.0, connector, alerts))
    }

    /// The class that counts, with the statement that proves it where money moves.
    fn verdict(
        &self,
        call: &Call,
        found: &Facts,
        sent: Sent,
        outcome: &Outcome,
        alerts: &mut Alerts,
    ) -> Result<(Verdict, Option<String>), Fault> {
        let reply = match outcome {
            Outcome::Answer(reply) => reply.as_ref(),
            Outcome::Silence => None,
        };
        let limit = self.ports().settings().answer_bytes;
        let mut verdict = match outcome {
            Outcome::Silence => (Class::Unknown, Some(Detail::Timeout)),
            Outcome::Answer(_) => judged(reply, found.kind, sent.enquiry, limit),
        };
        let absent = (Class::NotSent, Some(Detail::NotKnown));
        if verdict == absent && !self.absence(call, found)? {
            verdict = (Class::Unknown, Some(Detail::NotKnownYet));
        }
        // An enquiry that did not leave says nothing about the request.
        if sent.enquiry && verdict.0 == Class::NotSent && verdict != absent {
            verdict = (Class::Unknown, Some(Detail::NotKnownYet));
        }
        let mut statement = None;
        if found.kind == OperationKind::Value {
            (verdict, statement) = self.stated(call, verdict, reply, alerts)?;
        }
        Ok((verdict, statement))
    }

    /// What counts for a call with money: the class only with the statement of the program that
    /// fits it (`CNX-023`, `CNX-024`). Without it the result is unknown.
    fn stated(
        &self,
        call: &Call,
        verdict: Verdict,
        reply: Option<&Reply>,
        alerts: &mut Alerts,
    ) -> Result<(Verdict, Option<String>), Fault> {
        let wanted = match verdict {
            (Class::Done, _) => SeenResult::Executed,
            (Class::Refused | Class::Busy, _) | (Class::NotSent, Some(Detail::NotKnown)) => {
                SeenResult::NotExecuted
            }
            (Class::Accepted | Class::Unknown, _) => SeenResult::Unknown,
            (Class::NotSent, _) => return Ok((verdict, None)),
        };
        let connector = call.json.text("connector_id")?;
        let program = self.ports().program(&connector).map(|p| p.identity());
        let (Some(instruction), Some(permit)) = (
            call.json
                .optional("instruction_hash")
                .and_then(|h| unhex(&h)),
            call.json.optional("permit_hash").and_then(|h| unhex(&h)),
        ) else {
            return Err(Fault::Damaged);
        };
        let text = reply.and_then(|r| r.statement.as_deref());
        let trust = self.ports().trust();
        let fits = program.zip(text).is_some_and(|(program, text)| {
            let hashes = (&instruction[..], &permit[..]);
            let now = self.0.clock.now();
            let seen = trust.outcome(&program, &connector, hashes, text, now);
            seen.is_some_and(|(result, reference)| {
                let answered = reply.and_then(|r| r.external_ref.as_ref());
                result.write() == wanted.write() && answered.is_none_or(|r| *r == reference)
            })
        });
        if fits {
            return Ok((verdict, text.map(str::to_owned)));
        }
        if verdict.0 == Class::Unknown {
            return Ok((verdict, None));
        }
        alerts.push(Alarm::StatementVoid);
        Ok(((Class::Unknown, Some(Detail::AnswerDiffers)), None))
    }

    /// The change of the row that follows from an answer.
    #[expect(clippy::too_many_arguments, reason = "the parts of one answer")]
    fn update(
        &self,
        call: &Call,
        found: &Facts,
        sent: Sent,
        next: After,
        (class, detail): (Class, Option<Detail>),
        reply: Option<&Reply>,
        statement: Option<&str>,
    ) -> Result<String, Fault> {
        let now = self.0.clock.now();
        let enquired = 0;
        let state = match next {
            After::Stays => {
                let next_enquiry = self.next_enquiry(call, found, call.state, enquired)?;
                let update = json!({"enquired": enquired, "next_enquiry_at": next_enquiry});
                return Ok(update.to_string());
            }
            After::Contradicts(claimed) => {
                let update = json!({"enquired": enquired, "contradiction": claimed.code(),
                    "next_attempt_at": millis(now)});
                return Ok(update.to_string());
            }
            After::Becomes(state) => state,
        };
        let finished = matches!(state, State::Done | State::Refused | State::NotExecuted);
        let again = if finished {
            Some(millis(now))
        } else if state == State::Waiting {
            let attempts = call.json.number("attempts")?;
            let asked = reply.and_then(|r| r.retry_after).map(millis);
            Some(self.retry_at(attempts).max(asked.unwrap_or(0)))
        } else {
            None
        };
        let proven = matches!(class, Class::Done | Class::Refused);
        let evidence = if sent.enquiry { "enquiry" } else { "answer" };
        Ok(json!({
            "state": state.code(),
            "class": class.code(),
            "detail": detail.map(Detail::code),
            "external_ref": reply.and_then(|r| r.external_ref.as_ref()).filter(|_| proven
                || class == Class::Accepted),
            "external_code": reply.and_then(|r| r.external_code.as_ref()).filter(|_| proven),
            "statement": statement,
            "evidence": finished.then_some(evidence),
            "expected_by": reply.and_then(|r| r.expected_by).map(millis),
            "next_attempt_at": again,
            "next_enquiry_at": self.next_enquiry(call, found, state, enquired)?,
            "enquired": enquired,
            "finished_at": finished.then_some(millis(now)),
        })
        .to_string())
    }

    /// When the module asks by itself: only about open calls without a movement, and not where
    /// the external system can only be read from its statement (`CNX-017`, `CNX-018`).
    fn next_enquiry(
        &self,
        call: &Call,
        found: &Facts,
        state: State,
        enquired: i32,
    ) -> Result<Option<i64>, Fault> {
        let open = matches!(state, State::Unknown | State::Accepted);
        let mute = found.json.optional("enquiry").as_deref() == Some("statement_only");
        if !open || mute || call.json.optional("movement_id").is_some() {
            return Ok(None);
        }
        let done = call
            .json
            .number("enquiries")?
            .saturating_add(i64::from(enquired));
        let schedule = &self.ports().settings().enquiry_schedule;
        let place = usize::try_from(done).unwrap_or(usize::MAX);
        let pause = schedule.get(place).or_else(|| schedule.last());
        Ok(pause.map(|pause| later_by(self.0.clock.now(), *pause)))
    }

    /// Twice as long after each attempt, drawn from the upper half of the delay.
    pub(crate) fn retry_at(&self, attempts: i64) -> i64 {
        let settings = self.ports().settings();
        let doublings = u32::try_from(attempts.saturating_sub(1))
            .unwrap_or(0)
            .min(20);
        let factor = 1_u32.checked_shl(doublings).unwrap_or(u32::MAX);
        let full = settings.retry_first.saturating_mul(factor);
        let full = full.min(settings.retry_longest);
        let mut bytes = [0_u8; 4];
        self.0.random.fill(&mut bytes);
        let half = full.as_millis() / 2;
        let drawn = u128::from(u32::from_be_bytes(bytes))
            .checked_rem(half.saturating_add(1))
            .unwrap_or(0);
        let wait = u64::try_from(half.saturating_add(drawn)).unwrap_or(u64::MAX);
        later_by(self.0.clock.now(), Duration::from_millis(wait))
    }
}

/// The failures that open a breaker (contract §5); a refusal is none.
fn counts_as_failure(detail: Detail) -> bool {
    matches!(
        detail,
        Detail::ConnectFailed
            | Detail::GateUnavailable
            | Detail::AuthenticationFailed
            | Detail::ExternalBusy
            | Detail::Timeout
            | Detail::ConnectionLost
            | Detail::ServerError
            | Detail::AnswerUnreadable
    )
}
