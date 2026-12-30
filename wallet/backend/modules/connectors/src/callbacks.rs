// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Messages of external systems (§4.5): checked, stored once and only then acknowledged
//! (`CNX-040` to `CNX-043`). No content is kept but the original, sealed for the program.

use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use serde_json::json;

use crate::classify::Passing;
use crate::decode::parsed;
use crate::fault::Fault;
use crate::module::{CHECK_TIME, ConnectorModule};
use crate::outside::{Alarm, HttpAnswer, Raw, Reading};
use crate::queries::{
    AddInbound, CallbackSpecOf, FindRegistration, LockMessage, MessageRows, Refuse, Repeated,
    Route, SetAnswer,
};
use crate::records::uuid;
use crate::send::millis;
use crate::tell::tell;
use crate::{
    ConnectorCallbackRefused, ConnectorError, ConnectorEvent, ConnectorHeader,
    ConnectorInboundCallback, ConnectorRefusalReason as Reason, DeliverRequest, DeliverResponse,
    ReceiveCallbackRequest, ReceiveCallbackResponse,
};

/// The safe answer of §4.5 for a callback that an external system waits on.
pub(crate) fn safe_answer(name: &str) -> Option<&'static str> {
    match name {
        "AuthorisationRequested" => Some(r#"{"decision":"decline"}"#),
        "PaymentReceived" | "RemittanceReceived" => Some(r#"{"decision":"rejected"}"#),
        "PayeeCheckRequested" => Some(r#"{"result":"not_possible"}"#),
        _ => None,
    }
}

fn waits(callback: &ConnectorInboundCallback) -> bool {
    callback.answer_by.is_some() && safe_answer(callback.name.as_str()).is_some()
}

/// One message as it is stored.
struct Message<'a> {
    connector: &'a str,
    raw_hash: &'a str,
    sealed: Option<&'a [String]>,
    callbacks: &'a [ConnectorInboundCallback],
}

/// What became of the storing.
enum Stored {
    /// New rows, in the order of the message.
    New(Vec<RowId>),
    /// The message had arrived before; the sealed answer of the first time, if there is one.
    Again(Vec<RowId>, Option<Vec<u8>>),
    /// The same message ID with other content.
    Changed,
    /// A callback that the connector does not offer: the message is an item for staff.
    Unreadable,
}

/// The key under which a message counts once: the ID of its sender, otherwise its hash.
fn message_key(message: &Message<'_>) -> String {
    let first = message.callbacks.first();
    let id = first.and_then(|c| c.external_message_id.as_ref());
    id.map_or_else(
        || message.raw_hash.to_owned(),
        |id| format!("id:{}", id.reveal_for(&Passing)),
    )
}

fn plain(status: u32) -> ReceiveCallbackResponse {
    ReceiveCallbackResponse {
        status,
        headers: Vec::new(),
        body_parts: Vec::new(),
    }
}

impl ConnectorModule {
    /// The answer to a message of a callback address. Whatever cannot be stored is answered
    /// with 503, so that the sender repeats (`CNX-042`).
    pub(crate) async fn received(
        &self,
        ctx: &mut Context,
        request: ReceiveCallbackRequest,
    ) -> ReceiveCallbackResponse {
        let done = self.receive(ctx, &request).await;
        done.unwrap_or_else(|_| plain(503))
    }

    async fn receive(
        &self,
        ctx: &mut Context,
        request: &ReceiveCallbackRequest,
    ) -> Result<ReceiveCallbackResponse, Fault> {
        let path = request.callback_path.as_str();
        let sender = request.sender_address.reveal_for(&Passing).as_str();
        let now = self.now();
        let route = ctx.read_boxed(|rx| {
            Box::pin(
                async move { Ok::<_, Fault>(rx.optional::<Route>((path, sender, now)).await?) },
            )
        });
        let Some((connector, listed, blocked)) = route.await? else {
            return Ok(plain(404));
        };
        let size = request.sealed_parts.iter().map(|p| p.as_str().len());
        let size = size.fold(0_usize, usize::saturating_add) / 4;
        let size = size.saturating_mul(3);
        let early = if blocked {
            Some((429, Reason::Unread))
        } else if size > self.ports().settings().callback_bytes {
            Some((413, Reason::TooLarge))
        } else {
            (!listed).then_some((401, Reason::Address))
        };
        if let Some((status, reason)) = early {
            self.refused(ctx, &connector, sender, reason).await?;
            return Ok(plain(status));
        }
        self.proven_message(ctx, request, (&connector, sender))
            .await
    }

    async fn proven_message(
        &self,
        ctx: &mut Context,
        request: &ReceiveCallbackRequest,
        (connector, sender): (&str, &str),
    ) -> Result<ReceiveCallbackResponse, Fault> {
        let Some(program) = self.ports().program(connector) else {
            return Ok(plain(503));
        };
        let sealed: Vec<String> = request
            .sealed_parts
            .iter()
            .map(|p| p.as_str().to_owned())
            .collect();
        let raw = Raw {
            connector_id: connector.to_owned(),
            sealed_parts: sealed.clone(),
            raw_hash: request.raw_hash.as_str().to_owned(),
            received_at: request.received_at,
        };
        let read = tokio::time::timeout(CHECK_TIME, program.read_callback(raw)).await;
        let callbacks = match read.ok().flatten() {
            None => return Ok(plain(503)),
            Some(Reading::Refused(reason)) => {
                self.refused(ctx, connector, sender, reason).await?;
                return Ok(plain(401));
            }
            Some(Reading::Unreadable) => {
                self.unreadable(ctx, connector, request.raw_hash.as_str())
                    .await?;
                return Ok(plain(200));
            }
            Some(Reading::Read(callbacks)) => callbacks,
        };
        let message = Message {
            connector,
            raw_hash: request.raw_hash.as_str(),
            sealed: Some(&sealed),
            callbacks: &callbacks,
        };
        match self.stored(ctx, &message).await? {
            Stored::Changed => Ok(plain(409)),
            Stored::Unreadable => Ok(plain(200)),
            Stored::Again(_, Some(answer)) => self.kept(&message, &answer),
            // New, or a repeat without an answer: the decision is never given late, so a
            // repeat of a waiting one gets the safe one.
            Stored::New(rows) | Stored::Again(rows, None) => {
                self.answered(ctx, &message, &rows).await
            }
        }
    }

    /// Stores every callback of a message in one transaction, or finds the first one.
    async fn stored(&self, ctx: &mut Context, message: &Message<'_>) -> Result<Stored, Fault> {
        let key = message_key(message);
        let ids: Vec<RowId> = message.callbacks.iter().map(|_| self.new_row()).collect();
        let now = millis(self.0.clock.now());
        let boundary = Boundary::new("connector.Stored", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.ReceiveCallback"), |tx| {
            let (key, ids) = (key.clone(), ids.clone());
            Box::pin(async move { self.store_in(tx, message, &key, ids, now).await })
        });
        let stored = done.await?;
        if matches!(stored, Stored::Changed) {
            let ports = self.ports();
            ports.alarm(message.connector, Alarm::MessageChanged);
        }
        Ok(stored)
    }

    async fn store_in(
        &self,
        tx: &mut Tx<'_>,
        message: &Message<'_>,
        key: &str,
        ids: Vec<RowId>,
        now: i64,
    ) -> Result<Stored, Fault> {
        let connector = message.connector;
        tx.optional::<LockMessage>((connector, key)).await?;
        let before = tx.all::<MessageRows>((connector, key)).await?;
        if !before.is_empty() {
            if before.iter().any(|row| row.1 != message.raw_hash) {
                return Ok(Stored::Changed);
            }
            tx.run::<Repeated>((connector, key)).await?;
            let answer = before.iter().find_map(|row| row.3.clone());
            return Ok(Stored::Again(before.iter().map(|r| r.0).collect(), answer));
        }
        // All specs first: a message with one unknown callback is stored as a whole or not.
        let mut specs = Vec::new();
        for callback in message.callbacks {
            let name = callback.name.as_str();
            let Some(spec) = tx.optional::<CallbackSpecOf>((connector, name)).await? else {
                self.open_item(tx, connector, "message_unreadable", message.raw_hash)
                    .await?;
                return Ok(Stored::Unreadable);
            };
            specs.push(spec);
        }
        for ((callback, spec), id) in message.callbacks.iter().zip(specs).zip(&ids) {
            let row = inbound_row(message, callback, spec, (*id, key, now));
            tx.run::<AddInbound>((&row,)).await?;
        }
        Ok(Stored::New(ids))
    }

    /// The answer after storing: at once, unless the external system waits for a decision.
    async fn answered(
        &self,
        ctx: &mut Context,
        message: &Message<'_>,
        rows: &[RowId],
    ) -> Result<ReceiveCallbackResponse, Fault> {
        let mut waiting = message.callbacks.iter().zip(rows);
        let Some((callback, id)) = waiting.find(|(callback, _)| waits(callback)) else {
            return Ok(plain(200));
        };
        // Money leaves only over the connection of the gate (`CNX-047`): a decision that
        // came over a callback address never carries any.
        let answer = self.decision(ctx, *id, callback, false).await?;
        let Some(program) = self.ports().program(message.connector) else {
            return Ok(plain(503));
        };
        let written = program.write_answer(message.connector.to_owned(), answer);
        let written = tokio::time::timeout(CHECK_TIME, written).await;
        let Some(written) = written.ok().flatten() else {
            return Ok(plain(503));
        };
        self.keep_answer(ctx, message, &written).await?;
        Ok(response(written))
    }

    async fn keep_answer(
        &self,
        ctx: &mut Context,
        message: &Message<'_>,
        answer: &HttpAnswer,
    ) -> Result<(), Fault> {
        let key = message_key(message);
        let clear = json!([answer.status, answer.headers, answer.body_parts]).to_string();
        let to = format!("{} {key}", message.connector);
        let sealed = self.0.sealer.seal(&to, clear.as_bytes());
        let sealed = sealed.ok_or(Fault::Damaged)?;
        let (connector, key, sealed) = (message.connector, key.as_str(), &sealed[..]);
        let boundary = Boundary::new("connector.KeepAnswer", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.ReceiveCallback"), |tx| {
            Box::pin(
                async move { Ok::<_, Fault>(tx.run::<SetAnswer>((connector, key, sealed)).await?) },
            )
        });
        done.await.map(drop)
    }

    fn kept(&self, message: &Message<'_>, sealed: &[u8]) -> Result<ReceiveCallbackResponse, Fault> {
        let to = format!("{} {}", message.connector, message_key(message));
        let clear = self.0.sealer.open(&to, sealed).ok_or(Fault::Damaged)?;
        let (status, headers, body_parts) =
            serde_json::from_slice(&clear).map_err(|_| Fault::Damaged)?;
        Ok(response(HttpAnswer {
            status,
            headers,
            body_parts,
        }))
    }

    /// Records a refused message, without anything of its content (`CNX-041`).
    async fn refused(
        &self,
        ctx: &mut Context,
        connector: &str,
        sender: &str,
        reason: Reason,
    ) -> Result<(), Fault> {
        let limit = self.ports().settings().refusal_limit;
        let now = self.now();
        let sender: String = sender.chars().take(64).collect();
        let sender = sender.as_str();
        let subject = self.new_row();
        let boundary = Boundary::new("connector.Refused", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.ReceiveCallback"), |tx| {
            Box::pin(async move {
                let row = (connector, sender, reason.code(), now, limit);
                let number = tx.optional::<Refuse>(row).await?.map_or(0, |r| r.0);
                if number > 0 {
                    let event = ConnectorEvent::CallbackRefused(ConnectorCallbackRefused {
                        connector_id: parsed(connector)?,
                        reason,
                        number: u32::try_from(number).map_err(|_| Fault::Damaged)?,
                    });
                    // A connector ID is no subject of an event.
                    tell(tx, uuid(subject), &event).await?;
                }
                Ok::<_, Fault>(())
            })
        });
        done.await
    }

    async fn unreadable(
        &self,
        ctx: &mut Context,
        connector: &str,
        raw_hash: &str,
    ) -> Result<(), Fault> {
        let boundary = Boundary::new("connector.Unreadable", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.ReceiveCallback"), |tx| {
            Box::pin(async move {
                self.open_item(tx, connector, "message_unreadable", raw_hash)
                    .await
            })
        });
        done.await
    }

    /// A message that came over a connection of the gate, already proven and read. It is
    /// `stored` only when its owner has every callback or the call is still to be found:
    /// otherwise the gate keeps it and delivers again, because no content is kept here.
    pub(crate) async fn delivered(
        &self,
        ctx: &mut Context,
        request: DeliverRequest,
    ) -> Result<DeliverResponse, Fault> {
        let name = request.connector_id.as_str();
        let found = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.optional::<FindRegistration>((name,)).await?) })
        });
        if found.await?.is_none() {
            return Err(ConnectorError::ConnectorUnknown.into());
        }
        let message = Message {
            connector: request.connector_id.as_str(),
            raw_hash: request.raw_hash.as_str(),
            sealed: None,
            callbacks: &request.callbacks,
        };
        let (rows, repeated) = match self.stored(ctx, &message).await? {
            Stored::New(rows) => (rows, false),
            Stored::Again(rows, _) => (rows, true),
            Stored::Changed => return Err(ConnectorError::SenderNotProven.into()),
            Stored::Unreadable => (Vec::new(), false),
        };
        let mut answers = Vec::new();
        let mut stored = true;
        for (callback, id) in message.callbacks.iter().zip(rows) {
            if waits(callback) {
                answers.push(self.decision(ctx, id, callback, true).await?);
            } else {
                stored &= self.hand_one(ctx, id, Some(callback)).await?;
            }
        }
        Ok(DeliverResponse {
            stored,
            repeated,
            answers,
        })
    }
}

/// The row of one callback, as the query takes it.
fn inbound_row(
    message: &Message<'_>,
    callback: &ConnectorInboundCallback,
    (owner, result): (String, bool),
    (id, key, now): (RowId, &str, i64),
) -> String {
    let text = |t: &kit_contract::PersonalText| t.reveal_for(&Passing).as_str().to_owned();
    let occurred = callback.occurred_at.map(millis);
    json!({
        "id": uuid(id), "connector_id": message.connector, "name": callback.name.as_str(),
        "callback_ref": callback.callback_ref.as_str(), "message_key": key,
        "raw_hash": message.raw_hash, "owner": owner, "result": result,
        "request_key": callback.request_key.as_ref().map(kit_contract::UuidText::as_str),
        "external_ref": callback.external_ref.as_ref().map(text),
        "position": occurred.unwrap_or(now), "now": now, "occurred_at": occurred,
        "answer_by": callback.answer_by.map(millis), "sealed": message.sealed,
    })
    .to_string()
}

fn response(answer: HttpAnswer) -> ReceiveCallbackResponse {
    let header = |(name, value): (String, String)| {
        Some(ConnectorHeader {
            name: parsed(&name).ok()?,
            value: parsed(&value).ok()?,
        })
    };
    ReceiveCallbackResponse {
        status: answer.status,
        headers: answer.headers.into_iter().filter_map(header).collect(),
        body_parts: answer
            .body_parts
            .iter()
            .filter_map(|p| parsed(p).ok())
            .collect(),
    }
}
