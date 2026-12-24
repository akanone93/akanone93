// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One attempt: recorded and committed before it leaves (`CNX-010`), bounded in time without
//! a transaction held (`CNX-030`, `CNX-031`), and settled into one class (`CNX-013`).

use core::time::Duration;
use std::sync::Arc;

use kit_contract::{Value, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_ids::{Instant, MovementId};
use proofs::{SeenResult, Word};
use serde_json::json;
use tokio::sync::oneshot;
use tokio::task::JoinSet;

use crate::classify::{After, Before, after, judged};
use crate::fault::{Fault, refusal};
use crate::gate::{Permission, Work, permitted};
use crate::module::{ConnectorModule, hex};
use crate::outside::{Alarm, Exchange, Later, Program, Reply};
use crate::queries::{AddAttempt, AnswerAttempt, Bind, Due, Settle, Stale, Used};
use crate::records::{Call, Facts, Json, facts, locked, uuid};
use crate::registry::OperationKind;
use crate::statements::{Order, Wanted};
use crate::tell::tell;
use crate::{
    ConnectorAnswerClass as Class, ConnectorBuildContentRequest, ConnectorBuildContentResponse,
    ConnectorCallState as State, ConnectorDetail as Detail, ConnectorError, ConnectorEvent,
    ConnectorPermitRefused, ConnectorPiece,
};

/// The time that the part waits for a late answer before it assigns the class itself.
const GRACE: Duration = Duration::from_millis(500);
/// How long a late answer is still awaited and used.
const LATE: Duration = Duration::from_secs(120);
/// The longest wait for the owner of a call.
const OWNER_TIME: Duration = Duration::from_secs(10);
/// When a call that cannot be sent now is looked at again.
const LATER: Duration = Duration::from_secs(1);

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

/// A stored call that is about to be sent.
struct Ready {
    program: Arc<dyn Program>,
    exchange: Exchange,
    order: Option<Order>,
    timeout: Duration,
}

pub(crate) fn millis(at: Instant) -> i64 {
    at.unix_millis()
}

pub(crate) fn later_by(at: Instant, time: Duration) -> i64 {
    millis(at).saturating_add(i64::try_from(time.as_millis()).unwrap_or(i64::MAX))
}

impl ConnectorModule {
    /// Starts an attempt for each stored call that is due, up to `limit`. Each runs by itself,
    /// so that no connector delays another; the set is for who wants to wait.
    ///
    /// # Errors
    /// An unavailable database.
    pub async fn send_due(
        &self,
        ctx: &mut Context,
        limit: i64,
    ) -> Result<JoinSet<()>, kit_contract::Refusal<ConnectorError>> {
        let now = self.now();
        let due = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.all::<Due>((now, limit)).await?) })
        });
        let mut running = JoinSet::new();
        for (id,) in due.await.map_err(refusal)? {
            let module = self.clone();
            running.spawn(async move {
                let mut ctx = module.ports().context();
                // A fault leaves the call as it is recorded; the next round goes on from there.
                drop(module.attempt(&mut ctx, id).await);
            });
        }
        Ok(running)
    }

    /// Counts every attempt as `unknown` whose answer was not stored in time, for example
    /// because a process stopped (`CNX-013`). It sends nothing.
    ///
    /// # Errors
    /// An unavailable database.
    pub async fn recover(
        &self,
        ctx: &mut Context,
        limit: i64,
    ) -> Result<usize, kit_contract::Refusal<ConnectorError>> {
        let now = self.now();
        let stale = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.all::<Stale>((now, limit)).await?) })
        });
        let stale = stale.await.map_err(refusal)?;
        for (call, number) in &stale {
            let sent = Sent {
                call: *call,
                enquiry: false,
                number: *number,
            };
            let settled = self.settle(ctx, sent, Outcome::Silence).await;
            settled.map_err(refusal)?;
        }
        Ok(stale.len())
    }

    async fn attempt(&self, ctx: &mut Context, id: RowId) -> Result<(), Fault> {
        let Some(ready) = self.prepare(ctx, id).await? else {
            return Ok(());
        };
        let Ready {
            program,
            exchange,
            order,
            timeout,
        } = ready;
        if !self.record(ctx, id, order.as_ref(), &exchange).await? {
            return Ok(());
        }
        let sent = Sent {
            call: id,
            enquiry: false,
            number: exchange.attempt,
        };
        let work = async move { program.send(exchange).await };
        self.await_answer(ctx, sent, work, timeout).await.map(drop)
    }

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
        id: RowId,
        number: i32,
        reply: Option<&Reply>,
    ) -> Result<(Class, Option<Detail>), Fault> {
        let limit = self.ports().settings().answer_bytes;
        let verdict = judged(reply, OperationKind::Reading, false, limit);
        let at = millis(self.0.clock.now());
        let detail = verdict.1.map(Detail::code);
        let failed = verdict.1.is_some_and(counts_as_failure);
        let done = ctx.transaction_boxed(Cause::operation("connector.Settle"), |tx| {
            Box::pin(async move {
                let row = (id, "read", number, at, verdict.0.code(), detail, failed);
                Ok::<_, Fault>(tx.run::<AnswerAttempt>(row).await?)
            })
        });
        done.await?;
        Ok(verdict)
    }

    /// Looks at a waiting call, asks its owner for the content and proves what money needs.
    async fn prepare(&self, ctx: &mut Context, id: RowId) -> Result<Option<Ready>, Fault> {
        let Some((call, found)) = self.waiting(ctx, id).await? else {
            return Ok(None);
        };
        let connector = call.text("connector_id")?;
        let owner = self.ports().owner(&call.text("owner")?);
        let (Some(program), Some(owner)) = (self.ports().program(&connector), owner) else {
            return Ok(None);
        };
        let request = ConnectorBuildContentRequest {
            call_id: parsed(&uuid(id))?,
            operation: parsed(&call.text("operation")?)?,
            request_key: parsed(&call.text("request_key")?)?,
            owner_ref: call
                .optional("owner_ref")
                .as_deref()
                .map(parsed)
                .transpose()?,
            movement_id: call
                .optional("movement_id")
                .as_deref()
                .map(movement)
                .transpose()?,
        };
        let built = tokio::time::timeout(OWNER_TIME, owner.build(request)).await;
        let Some(built) = built.ok().flatten() else {
            return Ok(None);
        };
        if built.no_longer_wanted {
            self.end(ctx, id, None, None).await?;
            return Ok(None);
        }
        let parts = built.content_parts.iter();
        let hash =
            self.content_hash(parts.map(|p| p.reveal_for(&crate::classify::Passing).as_str()));
        if hash != call.text("content_hash")? {
            self.end(ctx, id, None, Some(Alarm::ContentChanged)).await?;
            return Ok(None);
        }
        self.ready(ctx, id, &call, &found, program, built).await
    }

    /// The call and its facts, if it may be sent now.
    async fn waiting(&self, ctx: &mut Context, id: RowId) -> Result<Option<(Json, Facts)>, Fault> {
        let now = self.0.clock.now();
        let done = ctx.transaction_boxed(Cause::operation("connector.SendCall"), |tx| {
            Box::pin(async move {
                let Some(call) = locked(tx, id).await? else {
                    return Ok::<_, Fault>(None);
                };
                if call.state != State::Waiting {
                    return Ok(None);
                }
                if call.json.instant("send_before").is_some_and(|at| at <= now) {
                    let update = ended(now, None, None);
                    tx.run::<Settle>((id, &update)).await?;
                    return Ok(None);
                }
                let connector = call.json.text("connector_id")?;
                let found = facts(tx, &connector, &call.json.text("operation")?).await?;
                let state = (found.r#use, found.health);
                if permitted(Work::StoredWaiting, state, false, false) != Permission::Send {
                    let update = json!({"next_attempt_at": later_by(now, LATER), "enquired": 0});
                    tx.run::<Settle>((id, &update.to_string())).await?;
                    return Ok(None);
                }
                Ok(Some((call.json, found)))
            })
        });
        done.await
    }

    async fn ready(
        &self,
        ctx: &mut Context,
        id: RowId,
        call: &Json,
        found: &Facts,
        program: Arc<dyn Program>,
        built: ConnectorBuildContentResponse,
    ) -> Result<Option<Ready>, Fault> {
        let timeout = Duration::from_millis(found.timeout_ms()?);
        let attempt = i32::try_from(call.number("attempts")?.saturating_add(1));
        let value = found.kind == OperationKind::Value;
        let instruction = built
            .instruction
            .as_ref()
            .and_then(|t| unbase64(t.as_str()));
        let permit = built.permit.as_ref().and_then(|t| unbase64(t.as_str()));
        let order = match (&instruction, &permit) {
            (Some(instruction), Some(permit)) if value => {
                self.proven(call, &program.identity(), instruction, permit)?
            }
            _ => None,
        };
        let carries = built.instruction.is_some() || built.permit.is_some();
        let fault = match &order {
            None if value || carries => Some(ConnectorError::PermitInvalid),
            Some(order)
                if found
                    .largest(&order.currency)
                    .is_none_or(|l| order.amount > l) =>
            {
                Some(ConnectorError::OperationNotSupported)
            }
            _ => None,
        };
        if let Some(fault) = fault {
            self.end(ctx, id, Some(fault), None).await?;
            return Ok(None);
        }
        let deadline = crate::send::later_by(self.0.clock.now(), timeout);
        let exchange = Exchange {
            connector_id: call.text("connector_id")?,
            operation: call.text("operation")?,
            request_key: call.text("request_key")?,
            request_number: call.number("request_number")?,
            attempt: attempt.map_err(|_| Fault::Damaged)?,
            deadline: Instant::from_unix_millis(deadline).map_err(|_| Fault::Damaged)?,
            instruction: instruction.filter(|_| value),
            permit: permit.filter(|_| value),
            purpose: call.optional("purpose"),
            content: built.content_parts,
        };
        Ok(Some(Ready {
            program,
            exchange,
            order,
            timeout,
        }))
    }

    /// Proves instruction and permit for this call. With money the call is sent until exactly
    /// the end of the permit, and for the movement it was stored for.
    fn proven(
        &self,
        call: &Json,
        program: &str,
        instruction: &str,
        permit: &str,
    ) -> Result<Option<Order>, Fault> {
        let (connector, operation) = (call.text("connector_id")?, call.text("operation")?);
        let key = call.text("request_key")?;
        let wanted = Wanted {
            program,
            connector: &connector,
            operation: &operation,
            request_key: &key,
        };
        let trust = self.ports().trust();
        let order = trust.order(wanted, instruction, permit, self.0.clock.now());
        let ends = call.instant("send_before").map(millis);
        let movement = call.optional("movement_id");
        Ok(order.filter(|order| {
            movement.as_deref() == Some(order.movement.as_str())
                && i64::try_from(order.not_after_ms).ok() == ends
        }))
    }

    /// Ends a waiting call that has not left.
    async fn end(
        &self,
        ctx: &mut Context,
        id: RowId,
        fault: Option<ConnectorError>,
        alarm: Option<Alarm>,
    ) -> Result<(), Fault> {
        let now = self.0.clock.now();
        let refused = matches!(fault, Some(ConnectorError::PermitInvalid));
        let reason = fault.map(|f| match f {
            ConnectorError::PermitInvalid => "WLT-1607",
            _ => "WLT-1603",
        });
        let done = ctx.transaction_boxed(Cause::operation("connector.SendCall"), |tx| {
            Box::pin(async move {
                let Some(call) = locked(tx, id).await?.filter(|c| c.state == State::Waiting) else {
                    return Ok::<_, Fault>(None);
                };
                let detail = refused.then_some(Detail::PermitInvalid);
                tx.run::<Settle>((id, &ended(now, reason, detail))).await?;
                if refused {
                    permit_refused(tx, &call).await?;
                }
                call.json.text("connector_id").map(Some)
            })
        });
        let connector = done.await?;
        let alarm = alarm.or(refused.then_some(Alarm::PermitRefused));
        if let (Some(connector), Some(alarm)) = (connector, alarm) {
            self.ports().alarm(&connector, alarm);
        }
        Ok(())
    }

    /// Records the attempt and sets the call to `sending`, in one transaction. Only after it
    /// has committed may the request leave.
    async fn record(
        &self,
        ctx: &mut Context,
        id: RowId,
        order: Option<&Order>,
        exchange: &Exchange,
    ) -> Result<bool, Fault> {
        let now = self.0.clock.now();
        let binding = json!({
            "now": millis(now),
            "instruction_id": order.map(|o| &o.instruction_id),
            "permit_id": order.map(|o| &o.permit_id),
            "instruction_hash": order.map(|o| hex(&o.instruction_hash)),
            "permit_hash": order.map(|o| hex(&o.permit_hash)),
            "exit": order.map(|o| &o.exit),
        })
        .to_string();
        let number = exchange.attempt;
        let done = ctx.transaction_boxed(Cause::operation("connector.SendCall"), |tx| {
            let binding = binding.clone();
            Box::pin(async move {
                let Some(call) = locked(tx, id).await?.filter(|c| c.state == State::Waiting) else {
                    return Ok::<_, Fault>(Some(false));
                };
                let connector = call.json.text("connector_id")?;
                let found = facts(tx, &connector, &exchange.operation).await?;
                let state = (found.r#use, found.health);
                if permitted(Work::StoredWaiting, state, false, false) != Permission::Send {
                    return Ok(Some(false));
                }
                if let Some(order) = order {
                    let key = (id, order.instruction_id.as_str(), order.permit_id.as_str());
                    if tx.optional::<Used>(key).await?.is_some() {
                        return Ok(None);
                    }
                }
                tx.run::<Bind>((id, &binding)).await?;
                let attempt = attempt_row(&found, id, exchange, "request", number, millis(now))?;
                tx.run::<AddAttempt>((&attempt,)).await?;
                Ok(Some(true))
            })
        });
        if let Some(recorded) = done.await? {
            return Ok(recorded);
        }
        // Instruction or permit stands in another call.
        let fault = Some(ConnectorError::PermitInvalid);
        self.end(ctx, id, fault, None).await.map(|()| false)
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
        let limit = self.ports().settings().answer_bytes;
        let mut verdict = match outcome {
            Outcome::Silence => (Class::Unknown, Some(Detail::Timeout)),
            Outcome::Answer(_) => judged(reply, found.kind, sent.enquiry, limit),
        };
        let absent = (Class::NotSent, Some(Detail::NotKnown));
        if verdict == absent && !self.absence(&call, &found)? {
            verdict = (Class::Unknown, Some(Detail::NotKnownYet));
        }
        // An enquiry that did not leave says nothing about the request.
        if sent.enquiry && verdict.0 == Class::NotSent && verdict != absent {
            verdict = (Class::Unknown, Some(Detail::NotKnownYet));
        }
        let mut statement = None;
        if found.kind == OperationKind::Value {
            (verdict, statement) = self.stated(&call, verdict, reply, &mut alerts)?;
        }
        if verdict.1 == Some(Detail::PermitInvalid) {
            permit_refused(tx, &call).await?;
            alerts.push(Alarm::PermitRefused);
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
        let update = self.update(
            &call,
            &found,
            sent,
            next,
            verdict,
            reply,
            statement.as_deref(),
        )?;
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
        Ok((verdict.0, connector, alerts))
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

/// The change that ends a call which has not been executed.
fn ended(now: Instant, reason: Option<&str>, detail: Option<Detail>) -> String {
    json!({
        "state": "not_executed",
        "class": detail.map(|_| "not_sent"),
        "detail": detail.map(Detail::code),
        "reason": reason,
        "finished_at": millis(now),
        "next_attempt_at": millis(now),
        "enquired": 0,
    })
    .to_string()
}

pub(crate) fn attempt_row(
    found: &Facts,
    call: RowId,
    exchange: &Exchange,
    kind: &str,
    number: i32,
    now: i64,
) -> Result<String, Fault> {
    Ok(json!({
        "call_id": uuid(call),
        "connector_id": exchange.connector_id,
        "operation": exchange.operation,
        "kind": kind,
        "number": number,
        "purpose": exchange.purpose,
        "now": now,
        "version": found.json.text("version")?,
        "document_id": found.json.text("document_id")?,
    })
    .to_string())
}

async fn permit_refused(tx: &mut Tx<'_>, call: &Call) -> Result<(), Fault> {
    let movement = call.json.optional("movement_id");
    let event = ConnectorEvent::PermitRefused(ConnectorPermitRefused {
        connector_id: parsed(&call.json.text("connector_id")?)?,
        call_id: parsed(&uuid(call.id))?,
        movement_id: movement.as_deref().map(self::movement).transpose()?,
        piece: ConnectorPiece::Program,
    });
    tell(tx, &uuid(call.id), &event).await
}

/// A text of the contract from a column of the database.
pub(crate) fn parsed<T: Wire>(text: &str) -> Result<T, Fault> {
    T::accept(Value::String(text.to_owned())).map_err(|_| Fault::Damaged)
}

fn movement(text: &str) -> Result<MovementId, Fault> {
    parsed(text)
}

/// Standard base64, as the interface carries a statement.
fn unbase64(text: &str) -> Option<String> {
    let (mut held, mut bits, mut bytes) = (0_u32, 0_u32, Vec::new());
    for sign in text.bytes().take_while(|sign| *sign != b'=') {
        let value = match sign {
            b'A'..=b'Z' => sign.wrapping_sub(b'A'),
            b'a'..=b'z' => sign.wrapping_sub(b'a').wrapping_add(26),
            b'0'..=b'9' => sign.wrapping_sub(b'0').wrapping_add(52),
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        held = (held << 6 | u32::from(value)) & 0x3fff;
        bits = bits.saturating_add(6);
        if bits >= 8 {
            bits = bits.saturating_sub(8);
            bytes.push(u8::try_from((held >> bits) & 0xff).ok()?);
        }
    }
    String::from_utf8(bytes).ok()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let pairs = text.as_bytes().chunks(2);
    pairs
        .map(|pair| u8::from_str_radix(core::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}
