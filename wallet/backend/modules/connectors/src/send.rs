// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One attempt: recorded and committed before it leaves (`CNX-010`), bounded in time without
//! a transaction held (`CNX-030`, `CNX-031`), and settled into one class (`CNX-013`).

use core::time::Duration;
use std::sync::Arc;

use kit_contract::{Value, Wire};
use kit_db::{Cause, Context, RowId, Tx};
use kit_ids::{Instant, MovementId};
use serde_json::json;
use tokio::task::JoinSet;

use crate::answer::{Outcome, Sent};
use crate::fault::{Fault, refusal};
use crate::gate::{Permission, Work};
use crate::module::{ConnectorModule, hex};
use crate::outside::{Alarm, Exchange, Program};
use crate::queries::{AddAttempt, Bind, Due, ScopeStopped, Settle, Stale, TargetState, Used};
use crate::records::{Call, Facts, Json, facts, locked, uuid};
use crate::registry::OperationKind;
use crate::statements::{Order, Wanted};
use crate::tell::tell;
use crate::{
    ConnectorBuildContentRequest, ConnectorBuildContentResponse, ConnectorCallState as State,
    ConnectorDetail as Detail, ConnectorError, ConnectorEvent, ConnectorPermitRefused,
    ConnectorPiece,
};

/// The longest wait for the owner of a call.
const OWNER_TIME: Duration = Duration::from_secs(10);
/// When a call that cannot be sent now is looked at again.
const LATER: Duration = Duration::from_secs(1);

/// The call, its facts and since when its slots recover.
type Waiting = (Json, Facts, Option<i64>);

/// What the target of a delivery permits.
#[derive(PartialEq, Eq)]
enum Target {
    /// Since when its breaker passes again, if it has blocked.
    Open(Option<i64>),
    /// Waits for its test or its breaker.
    Held,
    /// Removed or changed since the call was stored: the call is never sent.
    Gone,
}

async fn target_of(tx: &mut Tx<'_>, reference: &str, call: &Json) -> Result<Target, Fault> {
    let Some((.., state, version, blocked, recovered)) =
        tx.optional::<TargetState>((reference,)).await?
    else {
        return Ok(Target::Gone);
    };
    Ok(
        if state == "removed" || version != call.number("target_version")? {
            Target::Gone
        } else if state != "active" || blocked {
            Target::Held
        } else {
            Target::Open(recovered)
        },
    )
}

/// The slots and queue of a request: those of its connector, or of its target alone.
fn lane(exchange: &Exchange) -> String {
    match &exchange.target_ref {
        Some(target) => format!("{}/{target}", exchange.connector_id),
        None => exchange.connector_id.clone(),
    }
}

/// A stored call that is about to be sent.
pub(crate) struct Ready {
    program: Arc<dyn Program>,
    pub(crate) exchange: Exchange,
    pub(crate) order: Option<Order>,
    pub(crate) timeout: Duration,
    recovered: Option<i64>,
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
            recovered,
        } = ready;
        // Without a free slot, or above the count of the minute, the call waits its turn.
        let Some(_slot) = self.slot(&lane(&exchange), recovered) else {
            return Ok(());
        };
        if order.is_none() && !self.counted(ctx, &exchange).await? {
            return Ok(());
        }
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

    /// Looks at a waiting call, asks its owner for the content and proves what money needs.
    pub(crate) async fn prepare(
        &self,
        ctx: &mut Context,
        id: RowId,
    ) -> Result<Option<Ready>, Fault> {
        let Some((call, found, recovered)) = self.waiting(ctx, id).await? else {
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
        let personal = built
            .content_parts
            .iter()
            .any(|p| crate::foreign::personal(p.reveal_for(&crate::classify::Passing).as_str()));
        if personal && self.is_assistant(ctx, &connector).await? {
            let fault = Some(ConnectorError::ContentNotRedacted);
            self.end(ctx, id, fault, None).await?;
            return Ok(None);
        }
        self.ready(ctx, id, &call, (&found, recovered), program, built)
            .await
    }

    /// The call and its facts, if it may be sent now.
    async fn waiting(&self, ctx: &mut Context, id: RowId) -> Result<Option<Waiting>, Fault> {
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
                let target = match call.json.optional("target_ref") {
                    Some(reference) => target_of(tx, &reference, &call.json).await?,
                    None => Target::Open(found.recovered()),
                };
                if target == Target::Gone {
                    let update = ended(now, Some("WLT-1619"), None);
                    tx.run::<Settle>((id, &update)).await?;
                    return Ok(None);
                }
                if target == Target::Held || found.permits(Work::StoredWaiting) != Permission::Send
                {
                    let update = json!({"next_attempt_at": later_by(now, LATER), "enquired": 0});
                    tx.run::<Settle>((id, &update.to_string())).await?;
                    return Ok(None);
                }
                let recovered = match target {
                    Target::Open(recovered) => recovered,
                    Target::Held | Target::Gone => None,
                };
                Ok(Some((call.json, found, recovered)))
            })
        });
        done.await
    }

    async fn ready(
        &self,
        ctx: &mut Context,
        id: RowId,
        call: &Json,
        (found, recovered): (&Facts, Option<i64>),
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
            target_ref: call.optional("target_ref"),
            content: built.content_parts,
        };
        Ok(Some(Ready {
            program,
            exchange,
            order,
            timeout,
            recovered,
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
            ConnectorError::ContentNotRedacted => "WLT-1618",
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
    pub(crate) async fn record(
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
                let target = match &exchange.target_ref {
                    Some(reference) => target_of(tx, reference, &call.json).await?,
                    None => Target::Open(None),
                };
                if !matches!(target, Target::Open(_))
                    || found.permits(Work::StoredWaiting) != Permission::Send
                {
                    return Ok(Some(false));
                }
                if let Some(order) = order {
                    let scope = format!("exit:{}", order.exit);
                    if tx.optional::<ScopeStopped>((&scope,)).await?.is_some() {
                        return Ok(Some(false));
                    }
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

pub(crate) async fn permit_refused(tx: &mut Tx<'_>, call: &Call) -> Result<(), Fault> {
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
pub(crate) fn unbase64(text: &str) -> Option<String> {
    String::from_utf8(unbase64_bytes(text)?).ok()
}

/// The bytes of a text in standard base64.
pub(crate) fn unbase64_bytes(text: &str) -> Option<Vec<u8>> {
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
    Some(bytes)
}

pub(crate) fn unhex(text: &str) -> Option<Vec<u8>> {
    let pairs = text.as_bytes().chunks(2);
    pairs
        .map(|pair| u8::from_str_radix(core::str::from_utf8(pair).ok()?, 16).ok())
        .collect()
}
