// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Taking calls in: one row per request key, a repeat returns the first call and sends nothing
//! (`CNX-011`), and no content is stored (`CNX-021`).

use core::time::Duration;

use kit_contract::{Admitted, Halt, Module, PersonalText, UuidText};
use kit_db::{Cause, Context, RowId, Tx};
use kit_errors::codes::connectors::Connectors as Codes;
use kit_errors::{GeneralError, RecordId, ToRead, Unresolved};
use kit_flow::{Boundary, Moment};
use kit_ids::{ConsentId, MovementId};
use serde_json::json;

use crate::answer::Sent;
use crate::classify::Passing;
use crate::decode::parsed;
use crate::fault::{Fault, halt};
use crate::gate::{Permission, Work};
use crate::module::ConnectorModule;
use crate::outside::Exchange;
use crate::queries::{AddAttempt, CallJson, FindByKey, InsertCall, NextNumber, TargetState};
use crate::records::{Facts, facts, read_facts, row, uuid};
use crate::registry::{OperationKind, read_json};
use crate::rules::{MODELLED, check_holds};
use crate::send::{attempt_row, later_by, millis};
use crate::{
    CallDirectRequest, CallDirectResponse, ConnectorAnswerClass as Class, ConnectorCall,
    ConnectorCallState as State, ConnectorError, StoreCallRequest, op,
};

/// Whether an operation is a delivery to a target; the day export of the general ledger goes
/// to the address of that system.
fn names_target(operation: &str) -> bool {
    operation.starts_with("Deliver") && operation != "DeliverDayExport"
}

/// What a caller asks for, in either way of calling.
struct Asking {
    connector: String,
    operation: String,
    key: RowId,
    hash: String,
    purpose: Option<String>,
    owner_ref: Option<String>,
    movement: Option<String>,
    subject: Option<String>,
    consent: bool,
    owner: Module,
    direct: bool,
    send_before: Option<i64>,
    target: Option<String>,
}

/// What became of the taking in.
enum Taken {
    New(RowId, Facts, i64),
    /// The same request was taken before.
    Again(RowId),
}

pub(crate) fn caller(module: Option<Module>) -> Result<Module, Fault> {
    module.ok_or(Fault::General(GeneralError::NotAllowed))
}

/// The call of the first request with this key, if content and caller are the same.
async fn first(tx: &mut Tx<'_>, asked: &Asking) -> Result<Option<RowId>, Fault> {
    let key = (asked.connector.as_str(), asked.key);
    let Some((id, operation, owner, hash, mode, target)) = tx.optional::<FindByKey>(key).await?
    else {
        return Ok(None);
    };
    let same = operation == asked.operation
        && owner == asked.owner.name()
        && hash == asked.hash
        && (mode == "direct") == asked.direct
        && target == asked.target.as_deref().unwrap_or_default();
    if same {
        Ok(Some(id))
    } else {
        Err(GeneralError::KeyReused.into())
    }
}

/// Whether manifest and document cover the request of this caller (`CNX-005`, `CNX-022`,
/// `CNX-026`).
fn covered(found: &Facts, asked: &Asking) -> Result<(), Fault> {
    let value = found.kind == OperationKind::Value;
    // Money is never sent directly, and only `engine` orders it.
    // A delivery is stored with its target, never sent directly.
    let way = if asked.direct {
        !value && !names_target(&asked.operation)
    } else {
        found.kind != OperationKind::Reading
    };
    if !way {
        return Err(ConnectorError::OperationNotSupported.into());
    }
    if value && asked.owner != Module::Movement {
        return Err(GeneralError::NotAllowed.into());
    }
    if value && asked.movement.is_none() {
        return Err(Fault::invalid("movement_id"));
    }
    match &asked.purpose {
        Some(purpose) if !value && found.registered(purpose) => {}
        None if value => {}
        _ => return Err(Fault::invalid("purpose")),
    }
    if found.json.flag("consent") && !asked.consent {
        return Err(ConnectorError::ConsentReferenceMissing.into());
    }
    Ok(())
}

fn open_for(work: Work, found: &Facts) -> Result<(), Fault> {
    match found.permits(work) {
        Permission::Send => Ok(()),
        Permission::Stopped => Err(GeneralError::StoppedForSafety.into()),
        Permission::Wait | Permission::Closed => {
            Err(ConnectorError::ConnectorClosed { next_opening: None }.into())
        }
    }
}

impl ConnectorModule {
    /// A new ID of a call.
    pub(crate) fn new_row(&self) -> RowId {
        RowId::new(ConsentId::new(&*self.0.clock, &*self.0.random).to_bytes())
    }

    /// Whether the call is covered, and whether the model behind it was checked in time: one that
    /// nobody checked gives no answer, and the caller's own rules decide (`RSK-112`).
    fn covered(&self, found: &Facts, asked: &Asking) -> Result<(), Fault> {
        covered(found, asked)?;
        let checked = found.json.optional("model_checked_on");
        let months = self.ports().settings().model_review_months;
        if MODELLED.contains(&asked.operation.as_str())
            && !check_holds(checked.as_deref(), months, self.0.clock.now())
        {
            return Err(ConnectorError::ConnectorClosed { next_opening: None }.into());
        }
        Ok(())
    }

    /// Takes a call into the log, or finds the one that was taken before.
    async fn take(&self, tx: &mut Tx<'_>, asked: &Asking) -> Result<Taken, Fault> {
        if let Some(id) = first(tx, asked).await? {
            return Ok(Taken::Again(id));
        }
        let number = tx.optional::<NextNumber>((&asked.connector,)).await?;
        let number = number.ok_or(ConnectorError::ConnectorUnknown)?.0;
        let found = facts(tx, &asked.connector, &asked.operation).await?;
        self.covered(&found, asked)?;
        let target_version = Self::delivers(tx, asked).await?;
        open_for(Work::NewEffect, &found)?;
        let now = self.0.clock.now();
        if asked.send_before.is_some_and(|at| at <= millis(now)) {
            return Err(Fault::invalid("send_before"));
        }
        let id = self.new_row();
        let call = json!({
            "id": uuid(id), "connector_id": asked.connector, "operation": asked.operation,
            "mode": if asked.direct { "direct" } else { "stored" },
            "request_key": uuid(asked.key), "request_number": number, "owner": asked.owner.name(),
            "owner_ref": asked.owner_ref, "movement_id": asked.movement,
            "subject": asked.subject, "value": found.kind == OperationKind::Value,
            "purpose": asked.purpose, "content_hash": asked.hash,
            "state": if asked.direct { "sending" } else { "waiting" },
            "send_before": asked.send_before, "now": millis(now),
            "target_ref": asked.target, "target_version": target_version,
        });
        if tx.run::<InsertCall>((&call.to_string(),)).await? == 1 {
            return Ok(Taken::New(id, found, number));
        }
        // Somebody else was faster with the same key, or the movement has its call already.
        let other = first(tx, asked).await?;
        other
            .map(Taken::Again)
            .ok_or(ConnectorError::IllegalState.into())
    }

    pub(crate) async fn store(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::StoreCall>,
        request: StoreCallRequest,
    ) -> Result<ConnectorCall, Fault> {
        let asked = Asking {
            connector: request.connector_id.as_str().to_owned(),
            operation: request.operation.as_str().to_owned(),
            key: row(request.request_key.as_str())?,
            hash: request.content_hash.as_str().to_owned(),
            purpose: request.purpose.map(|p| p.as_str().to_owned()),
            owner_ref: request.owner_ref.map(|p| p.as_str().to_owned()),
            movement: request.movement_id.map(|m| m.to_string()),
            subject: request.subject.map(|s| s.as_str().to_owned()),
            consent: request.consent_id.is_some(),
            owner: caller(admitted.principal().calling_module())?,
            direct: false,
            send_before: Some(millis(request.send_before)),
            target: request.target_ref.map(|t| t.as_str().to_owned()),
        };
        let id = match self.take(tx, &asked).await? {
            Taken::New(id, ..) | Taken::Again(id) => id,
        };
        let text = tx
            .optional::<CallJson>((id, false))
            .await?
            .and_then(|row| row.0);
        read_json(&text.ok_or(Fault::Damaged)?)
    }

    /// The version of the target of a delivery: an active one of the caller on this connector
    /// (`CNX-076`). The call is sent only while the target stays as it is now.
    async fn delivers(tx: &mut Tx<'_>, asked: &Asking) -> Result<Option<i64>, Fault> {
        if !names_target(&asked.operation) {
            let none = asked.target.is_none();
            return none.then_some(None).ok_or(Fault::invalid("target_ref"));
        }
        let reference = asked.target.as_deref();
        let reference = reference.ok_or(ConnectorError::TargetNotActive)?;
        match tx.optional::<TargetState>((reference,)).await? {
            Some((connector, owner, state, version, ..))
                if connector == asked.connector
                    && owner == asked.owner.name()
                    && state == "active" =>
            {
                Ok(Some(version))
            }
            _ => Err(ConnectorError::TargetNotActive.into()),
        }
    }

    /// One call with its attempts, for who owns it or for staff.
    pub(crate) async fn call_of(
        &self,
        ctx: &mut Context,
        module: Option<Module>,
        call_id: &UuidText,
    ) -> Result<ConnectorCall, Fault> {
        let id = row(call_id.as_str())?;
        let found = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.optional::<CallJson>((id, true)).await?) })
        });
        let text = found.await?.and_then(|row| row.0);
        let call: ConnectorCall = read_json(&text.ok_or(GeneralError::NotFound)?)?;
        // A call of another module is as if it did not exist.
        if module.is_some_and(|m| m.name() != call.owner.as_str()) {
            return Err(GeneralError::NotFound.into());
        }
        Ok(call)
    }

    pub(crate) async fn direct(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::CallDirect>,
        request: CallDirectRequest,
    ) -> Result<CallDirectResponse, Halt<ConnectorError>> {
        let parts = request.content_parts.iter();
        let hashed = self.content_hash(parts.map(|p| p.reveal_for(&Passing).as_str()));
        if hashed != request.content_hash.as_str() {
            return Err(halt(Fault::invalid("content_hash")));
        }
        let asked = Self::asking(admitted, &request).map_err(halt)?;
        let now = self.0.clock.now();
        let left = u64::try_from(millis(admitted.deadline()).saturating_sub(millis(now)));
        let left =
            Duration::from_millis(left.map_err(|_| halt(GeneralError::DeadlineExceeded.into()))?);
        let (connector, operation) = (asked.connector.as_str(), asked.operation.as_str());
        let found = ctx
            .read_boxed(|rx| Box::pin(async move { read_facts(rx, connector, operation).await }));
        let found = found.await.map_err(halt)?;
        if request
            .content_parts
            .iter()
            .any(|p| crate::foreign::personal(p.reveal_for(&Passing).as_str()))
            && self.is_assistant(ctx, connector).await.map_err(halt)?
        {
            return Err(ConnectorError::ContentNotRedacted.into());
        }
        let parts = request.content_parts.iter();
        let parts = parts.map(|p| p.reveal_for(&Passing).as_str());
        if !crate::foreign::only_reported(operation, parts) {
            return Err(halt(Fault::invalid("content_parts")));
        }
        let timeout = Duration::from_millis(found.timeout_ms().map_err(halt)?).min(left);
        let mut exchange = Exchange {
            connector_id: asked.connector.clone(),
            operation: asked.operation.clone(),
            request_key: uuid(asked.key),
            request_number: 0,
            attempt: 1,
            deadline: kit_ids::Instant::from_unix_millis(later_by(now, timeout))
                .map_err(|_| halt(Fault::Damaged))?,
            instruction: None,
            permit: None,
            purpose: asked.purpose.clone(),
            target_ref: None,
            content: request.content_parts,
        };
        if found.kind == OperationKind::Reading {
            self.covered(&found, &asked).map_err(halt)?;
            open_for(Work::Reading, &found).map_err(halt)?;
            let _slot = self
                .queued(&exchange.connector_id, found.recovered(), timeout)
                .await
                .map_err(halt)?;
            if !self.counted(ctx, &exchange).await.map_err(halt)? {
                return Err(ConnectorError::ConnectorBusy.into());
            }
            return self.read_outside(ctx, &found, exchange, timeout).await;
        }
        let _slot = self
            .queued(&exchange.connector_id, found.recovered(), timeout)
            .await
            .map_err(halt)?;
        if !self.counted(ctx, &exchange).await.map_err(halt)? {
            return Err(ConnectorError::ConnectorBusy.into());
        }
        self.effect(ctx, asked, &mut exchange, timeout).await
    }

    fn asking(
        admitted: &Admitted<op::CallDirect>,
        request: &CallDirectRequest,
    ) -> Result<Asking, Fault> {
        Ok(Asking {
            connector: request.connector_id.as_str().to_owned(),
            operation: request.operation.as_str().to_owned(),
            key: row(request.request_key.as_str())?,
            hash: request.content_hash.as_str().to_owned(),
            purpose: request.purpose.as_ref().map(|p| p.as_str().to_owned()),
            owner_ref: request.owner_ref.as_ref().map(|p| p.as_str().to_owned()),
            movement: request.movement_id.map(|m| m.to_string()),
            subject: request.subject.as_ref().map(|s| s.as_str().to_owned()),
            consent: request.consent_id.is_some(),
            owner: caller(admitted.principal().calling_module())?,
            direct: true,
            send_before: None,
            target: None,
        })
    }

    /// A direct call with an effect. After it is recorded, every fault leaves it unknown.
    async fn effect(
        &self,
        ctx: &mut Context,
        asked: Asking,
        exchange: &mut Exchange,
        timeout: Duration,
    ) -> Result<CallDirectResponse, Halt<ConnectorError>> {
        let program = self.ports().program(&asked.connector);
        let program = program
            .ok_or_else(|| Halt::from(ConnectorError::ConnectorClosed { next_opening: None }))?;
        let taken = self
            .record_direct(ctx, &asked, exchange)
            .await
            .map_err(halt)?;
        let (id, sent) = match taken {
            Taken::Again(id) => (id, None),
            Taken::New(id, _, number) => {
                exchange.request_number = number;
                let sent = Sent {
                    call: id,
                    enquiry: false,
                    number: 1,
                };
                let request = exchange.clone();
                let boundary = Boundary::new("connector.Effect", "send", Moment::BeforeSending);
                self.0.boundaries.step_boundary(boundary);
                let work = async move { program.send(request).await };
                let answered = self.await_answer(ctx, sent, work, timeout).await;
                let answered =
                    answered.map_err(|_| Self::unknown(id, asked.movement.as_deref()))?;
                (id, Some(answered))
            }
        };
        let call = self
            .call_of(ctx, None, &parsed(&uuid(id)).map_err(halt)?)
            .await;
        let call = call.map_err(|_| Self::unknown(id, asked.movement.as_deref()))?;
        let class = sent.as_ref().map(|s| s.0);
        let content = sent.and_then(|s| s.1).map(|r| r.content);
        match sent_as(call.state) {
            Some(answer) => Ok(CallDirectResponse {
                external_ref: call.external_ref.clone(),
                class: answer,
                call: Some(call),
                content_parts: content.unwrap_or_default(),
            }),
            None if call.state == State::Refused => Err(ConnectorError::ExternalRefused.into()),
            None if call.state == State::NotExecuted
                && class.or(call.class) == Some(Class::Busy) =>
            {
                Err(ConnectorError::ConnectorBusy.into())
            }
            None if call.state == State::NotExecuted => {
                Err(ConnectorError::ConnectorClosed { next_opening: None }.into())
            }
            None => Err(Self::unknown(id, asked.movement.as_deref())),
        }
    }

    async fn record_direct(
        &self,
        ctx: &mut Context,
        asked: &Asking,
        exchange: &Exchange,
    ) -> Result<Taken, Fault> {
        let now = millis(self.0.clock.now());
        let boundary = Boundary::new("connector.RecordDirect", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.CallDirect"), |tx| {
            Box::pin(async move {
                let taken = self.take(tx, asked).await?;
                if let Taken::New(id, found, _) = &taken {
                    let attempt = attempt_row(found, *id, exchange, "request", 1, now)?;
                    tx.run::<AddAttempt>((&attempt,)).await?;
                }
                Ok::<_, Fault>(taken)
            })
        });
        done.await
    }

    pub(crate) fn unknown(call: RowId, movement: Option<&str>) -> Halt<ConnectorError> {
        let movement = movement.and_then(|m| MovementId::parse(m).ok());
        let record = || {
            let id = ConsentId::from_bytes(*call.as_bytes()).ok()?.to_string();
            RecordId::parse(&id.replacen(ConsentId::PREFIX, "cal", 1))
        };
        let read = movement
            .map(ToRead::from)
            .or_else(|| record().map(ToRead::from));
        match read {
            Some(read) => Halt::Unknown(Unresolved::new(Codes::OUTCOME_UNKNOWN, read)),
            None => halt(Fault::Damaged),
        }
    }

    /// A reading: it has an attempt and no call, and is sent once more if it did not leave.
    async fn read_outside(
        &self,
        ctx: &mut Context,
        found: &Facts,
        mut exchange: Exchange,
        timeout: Duration,
    ) -> Result<CallDirectResponse, Halt<ConnectorError>> {
        let of = (exchange.connector_id.clone(), exchange.operation.clone());
        let program = self.ports().program(&exchange.connector_id);
        let program = program.ok_or(ConnectorError::ConnectorClosed { next_opening: None })?;
        for number in 1..=2 {
            exchange.attempt = number;
            let id = self.new_row();
            let now = millis(self.0.clock.now());
            let attempt = attempt_row(found, id, &exchange, "read", number, now).map_err(halt)?;
            let boundary = Boundary::new("connector.ReadOutside", "store2", Moment::BeforeChange);
            self.0.boundaries.step_boundary(boundary);
            let added = ctx.transaction_boxed(Cause::operation("connector.CallDirect"), |tx| {
                let attempt = attempt.clone();
                Box::pin(async move { Ok::<_, Fault>(tx.run::<AddAttempt>((&attempt,)).await?) })
            });
            added.await.map_err(halt)?;
            let boundary = Boundary::new("connector.ReadOutside", "send", Moment::BeforeSending);
            self.0.boundaries.step_boundary(boundary);
            let sent = program.send(exchange.clone());
            let reply = tokio::time::timeout(timeout, sent).await.ok().flatten();
            let verdict = self
                .read_answered(ctx, (&of.0, &of.1), id, number, reply.as_ref())
                .await;
            let (class, detail) = verdict.map_err(halt)?;
            match class {
                Class::Done => {
                    let reply = reply.ok_or(ConnectorError::NoAnswer)?;
                    return Ok(CallDirectResponse {
                        call: None,
                        class,
                        external_ref: reply.external_ref.map(PersonalText::new),
                        content_parts: reply.content,
                    });
                }
                Class::Refused => return Err(ConnectorError::ExternalRefused.into()),
                Class::NotSent if number == 1 && detail.is_some() => {}
                _ => break,
            }
        }
        Err(ConnectorError::NoAnswer.into())
    }
}

/// The class that a finished or accepted direct call answers with.
fn sent_as(state: State) -> Option<Class> {
    match state {
        State::Done => Some(Class::Done),
        State::Accepted => Some(Class::Accepted),
        _ => None,
    }
}
