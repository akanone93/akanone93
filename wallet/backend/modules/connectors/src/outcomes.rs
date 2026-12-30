// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Finding out what became of an open call, ending it with evidence, and handing the result to
//! its owner until it is stored (`CNX-016` to `CNX-020`).

use core::time::Duration;

use kit_contract::{Module, Refusal};
use kit_db::{At, Cause, Context, RowId, Tx};
use kit_errors::GeneralError;
use kit_flow::{Boundary, Moment};
use kit_ids::Instant;
use serde_json::json;

use crate::answer::Sent;
use crate::decode::parsed;
use crate::fault::{Fault, refusal};
use crate::gate::{Permission, Work};
use crate::module::ConnectorModule;
use crate::outside::Inquiry;
use crate::queries::{
    AddAttempt, Aged, CallJson, Enquirable, Handed, NotHanded, Over, RepeatCall, RepeatCallback,
    Settle,
};
use crate::records::{Call, Facts, facts, locked, row, uuid};
use crate::registry::{OperationKind, read_json};
use crate::send::{later_by, millis};
use crate::tell::tell;
use crate::{
    CloseCallRequest, ConnectorCall, ConnectorCallState as State, ConnectorCloseResult as Result_,
    ConnectorError, ConnectorEvent, ConnectorEvidence as Evidence, ConnectorHandleResultRequest,
    ConnectorOutcomeUnknown, RepeatHandOverRequest,
};

/// The longest pause between two hand-overs; the first is one second.
const HAND_OVER_LONGEST: Duration = Duration::from_secs(300);

/// Whether "the external system does not know this request" proves that it was never executed
/// (`CNX-016`): late enough after the last attempt, with money also after the end of the
/// permit, while the system still keeps it, and never after it had accepted it.
fn proves_absence(call: &Call, found: &Facts, now: Instant) -> Result<bool, Fault> {
    let first = call.json.instant("first_sent_at").ok_or(Fault::Damaged)?;
    let mut last = millis(call.json.instant("last_sent_at").ok_or(Fault::Damaged)?);
    if found.kind == OperationKind::Value {
        last = last.max(call.json.instant("send_before").map_or(i64::MAX, millis));
    }
    let after = found.json.number("not_found_after_ms")?;
    let kept = found.json.number("kept_for_ms")?;
    Ok(millis(now) > last.saturating_add(after)
        && millis(now) < millis(first).saturating_add(kept)
        && !call.json.flag("was_accepted"))
}

impl ConnectorModule {
    /// Asks the external system about an open call. It never sends the request again.
    pub(crate) async fn ask(
        &self,
        ctx: &mut Context,
        module: Option<Module>,
        call_id: &str,
    ) -> Result<ConnectorCall, Fault> {
        let id = row(call_id)?;
        self.of_owner(ctx, module, id).await?;
        self.enquiry(ctx, id).await?;
        self.of_owner(ctx, module, id).await
    }

    async fn of_owner(
        &self,
        ctx: &mut Context,
        module: Option<Module>,
        id: RowId,
    ) -> Result<ConnectorCall, Fault> {
        let call_id = parsed(&uuid(id))?;
        self.call_of(ctx, module, &call_id).await
    }

    /// Enquires about the calls without a movement that are due, up to `limit`
    /// (`CNX-018`), and reports those that stay open too long.
    ///
    /// # Errors
    /// An unavailable database.
    pub async fn enquire_due(
        &self,
        ctx: &mut Context,
        limit: i64,
    ) -> Result<(), Refusal<ConnectorError>> {
        let now = self.now();
        let due = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.all::<Enquirable>((now, limit)).await?) })
        });
        for (id,) in due.await.map_err(refusal)? {
            self.enquiry(ctx, id).await.map_err(refusal)?;
        }
        self.report_aged(ctx, limit).await.map_err(refusal)
    }

    async fn enquiry(&self, ctx: &mut Context, id: RowId) -> Result<(), Fault> {
        let now = self.0.clock.now();
        let boundary = Boundary::new("connector.Enquiry", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let ready = ctx.transaction_boxed(Cause::operation("connector.Enquire"), |tx| {
            Box::pin(async move { self.record_enquiry(tx, id, now).await })
        });
        let Some((connector, inquiry, number, timeout)) = ready.await? else {
            return Ok(());
        };
        let Some(program) = self.ports().program(&connector) else {
            return Ok(());
        };
        let sent = Sent {
            call: id,
            enquiry: true,
            number,
        };
        let work = async move { program.enquire(inquiry).await };
        self.await_answer(ctx, sent, work, timeout).await.map(drop)
    }

    async fn record_enquiry(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
        now: Instant,
    ) -> Result<Option<(String, Inquiry, i32, Duration)>, Fault> {
        let call = locked(tx, id).await?.ok_or(Fault::Damaged)?;
        if !matches!(call.state, State::Accepted | State::Unknown) {
            return Ok(None);
        }
        let connector = call.json.text("connector_id")?;
        let operation = call.json.text("operation")?;
        let found = facts(tx, &connector, &operation).await?;
        let mute = found.json.optional("enquiry").as_deref() == Some("statement_only");
        if mute || found.permits(Work::Enquiry) != Permission::Send {
            return Ok(None);
        }
        let number = call.json.number("enquiries")?.saturating_add(1);
        let number = i32::try_from(number).map_err(|_| Fault::Damaged)?;
        let timeout = Duration::from_millis(found.timeout_ms()?);
        let instant = |name: &str| call.json.instant(name).ok_or(Fault::Damaged);
        let deadline = Instant::from_unix_millis(later_by(now, timeout));
        let inquiry = Inquiry {
            connector_id: connector.clone(),
            operation: operation.clone(),
            request_key: call.json.text("request_key")?,
            request_number: call.json.number("request_number")?,
            first_sent_at: instant("first_sent_at")?,
            last_sent_at: instant("last_sent_at")?,
            not_after: (found.kind == OperationKind::Value)
                .then(|| instant("send_before"))
                .transpose()?,
            was_accepted: call.json.flag("was_accepted"),
            deadline: deadline.map_err(|_| Fault::Damaged)?,
        };
        let attempt = json!({"call_id": uuid(id), "connector_id": connector,
            "operation": operation, "kind": "enquiry", "number": number, "now": millis(now),
            "version": found.json.text("version")?,
            "document_id": found.json.text("document_id")?});
        tx.run::<AddAttempt>((&attempt.to_string(),)).await?;
        // The number of this enquiry is taken, also if no answer is ever settled.
        let update = json!({"enquired": 1});
        tx.run::<Settle>((id, &update.to_string())).await?;
        Ok(Some((connector, inquiry, number, timeout)))
    }

    /// Whether an answer of "not known" counts now.
    pub(crate) fn absence(&self, call: &Call, found: &Facts) -> Result<bool, Fault> {
        proves_absence(call, found, self.0.clock.now())
    }

    async fn report_aged(&self, ctx: &mut Context, limit: i64) -> Result<(), Fault> {
        let now = self.0.clock.now();
        let age = self.ports().settings().unknown_alert_age;
        let before = At(now).earlier(age);
        let boundary = Boundary::new("connector.ReportAged", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.ReportOpen"), |tx| {
            Box::pin(async move {
                for (id, connector, operation, created) in tx.all::<Aged>((before, limit)).await? {
                    self.open_item(tx, &connector, "outcome_unknown", &uuid(id))
                        .await?;
                    let seconds = millis(now).saturating_sub(created) / 1000;
                    let event = ConnectorEvent::OutcomeUnknown(ConnectorOutcomeUnknown {
                        connector_id: parsed(&connector)?,
                        call_id: parsed(&uuid(id))?,
                        operation: parsed(&operation)?,
                        age: parsed(&format!("{seconds} s"))?,
                    });
                    tell(tx, &uuid(id), &event).await?;
                }
                Ok::<_, Fault>(())
            })
        });
        done.await
    }

    /// Hands the result of a final call to its owner again, after a fault of the owner.
    pub(crate) async fn repeated(
        &self,
        tx: &mut Tx<'_>,
        request: &RepeatHandOverRequest,
    ) -> Result<(), Fault> {
        let queued = match (&request.call_id, &request.callback_id) {
            (Some(call), None) => {
                let id = row(call.as_str())?;
                tx.run::<RepeatCall>((id, self.now())).await?
            }
            (None, Some(callback)) => {
                let id = row(callback.as_str())?;
                tx.run::<RepeatCallback>((id, self.now())).await?
            }
            _ => return Err(Fault::invalid("call_id")),
        };
        if queued > 0 {
            return Ok(());
        }
        if let Some(call) = &request.call_id {
            let found = tx
                .optional::<CallJson>((row(call.as_str())?, false))
                .await?;
            if found.and_then(|r| r.0).is_none() {
                return Err(GeneralError::NotFound.into());
            }
        }
        Err(ConnectorError::IllegalState.into())
    }

    /// Ends an open call with evidence, or stops waiting. A call with money is ended only by
    /// `movement`, whose decision is its evidence, and is never given up (`CNX-024`).
    pub(crate) async fn close(
        &self,
        tx: &mut Tx<'_>,
        module: Option<Module>,
        request: CloseCallRequest,
    ) -> Result<ConnectorCall, Fault> {
        let module = module.ok_or(Fault::General(GeneralError::NotAllowed))?;
        let id = row(request.call_id.as_str())?;
        let call = locked(tx, id)
            .await?
            .ok_or(Fault::General(GeneralError::NotFound))?;
        if call.json.text("owner")? != module.name() {
            return Err(GeneralError::NotFound.into());
        }
        let value = call.json.flag("value");
        let proof = match request.evidence {
            Some(Evidence::File) => Some("file"),
            Some(Evidence::Staff) => Some("staff"),
            _ => None,
        };
        let reference = request
            .evidence_ref
            .as_ref()
            .map(kit_contract::Code::as_str);
        let proven = proof.is_some() && reference.is_some();
        let state = match request.result {
            Result_::Done if proven => State::Done,
            Result_::Refused if proven => State::Refused,
            Result_::NotExecuted if proven && call.state == State::Unknown => State::NotExecuted,
            Result_::GivenUp if !value && proof.is_none() => State::GivenUp,
            _ => return Err(ConnectorError::IllegalState.into()),
        };
        if !matches!(call.state, State::Accepted | State::Unknown) {
            return Err(ConnectorError::IllegalState.into());
        }
        let now = millis(self.0.clock.now());
        let update = json!({"state": state.code(), "evidence": proof, "reason": reference,
            "finished_at": now, "next_attempt_at": now, "enquired": 0});
        tx.run::<Settle>((id, &update.to_string())).await?;
        let text = tx
            .optional::<CallJson>((id, false))
            .await?
            .and_then(|r| r.0);
        read_json(&text.ok_or(Fault::Damaged)?)
    }

    /// The calls whose result no owner has stored a day after it was final: the list of failed
    /// hand-overs (`CNX-019`). `RepeatHandOver` starts one again.
    ///
    /// # Errors
    /// An unavailable database.
    pub async fn not_handed_over(
        &self,
        ctx: &mut Context,
        limit: i64,
    ) -> Result<Vec<String>, Refusal<ConnectorError>> {
        let day_ago = At(self.0.clock.now()).earlier(Duration::from_hours(24));
        let found = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.all::<NotHanded>((day_ago, limit)).await?) })
        });
        let found = found.await.map_err(refusal)?;
        Ok(found.into_iter().map(|(id,)| uuid(id)).collect())
    }

    /// Hands every final result and every contradiction that is due to its owner, up to
    /// `limit`, with the same content each time until it is stored (`CNX-019`, `CNX-020`).
    ///
    /// # Errors
    /// An unavailable database.
    pub async fn hand_over(
        &self,
        ctx: &mut Context,
        limit: i64,
    ) -> Result<(), Refusal<ConnectorError>> {
        let now = self.now();
        let due = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.all::<Over>((now, limit)).await?) })
        });
        for (id,) in due.await.map_err(refusal)? {
            self.hand(ctx, id).await.map_err(refusal)?;
        }
        Ok(())
    }

    async fn hand(&self, ctx: &mut Context, id: RowId) -> Result<(), Fault> {
        let boundary = Boundary::new("connector.Hand", "store2", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let read = ctx.transaction_boxed(Cause::operation("connector.HandOver"), |tx| {
            Box::pin(async move {
                let call = locked(tx, id).await?.ok_or(Fault::Damaged)?;
                let text = tx
                    .optional::<CallJson>((id, false))
                    .await?
                    .and_then(|r| r.0);
                let contradicted = call.json.optional("contradiction").is_some();
                // Without a movement nobody else would look at a contradiction.
                if contradicted && call.json.optional("movement_id").is_none() {
                    let connector = call.json.text("connector_id")?;
                    self.open_item(tx, &connector, "contradiction", &uuid(id))
                        .await?;
                }
                let shown: ConnectorCall = read_json(&text.ok_or(Fault::Damaged)?)?;
                Ok::<_, Fault>((shown, contradicted, call.json.number("hand_overs")?))
            })
        });
        let (call, contradiction, tried) = read.await?;
        let owner = self.ports().owner(call.owner.as_str());
        let result = ConnectorHandleResultRequest {
            call,
            content_parts: Vec::new(),
            contradiction,
        };
        let stored = match owner {
            Some(owner) => {
                let waited = tokio::time::timeout(Duration::from_secs(10), owner.handle(result));
                waited.await.unwrap_or(false)
            }
            None => false,
        };
        let now = self.0.clock.now();
        let factor = 1_u32.checked_shl(u32::try_from(tried).unwrap_or(9).min(9));
        let pause = Duration::from_secs(u64::from(factor.unwrap_or(512))).min(HAND_OVER_LONGEST);
        let next = At(now).later(pause);
        let boundary = Boundary::new("connector.Hand", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.HandOver"), |tx| {
            Box::pin(async move {
                let row = (id, stored, At(now), next, contradiction);
                Ok::<_, Fault>(tx.run::<Handed>(row).await?)
            })
        });
        done.await.map(drop)
    }
}
