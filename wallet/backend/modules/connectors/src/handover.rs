// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Callbacks to their owners: one of a subject at a time, in order, and the decision an
//! external system waits for in time or never (`CNX-044` to `CNX-047`).

use core::time::Duration;

use kit_contract::{PersonalText, Refusal};
use kit_db::{Cause, Context, RowId, Tx};
use kit_flow::{Boundary, Moment};
use proofs::SeenResult;
use proofs::Word as _;
use serde_json::{Value, json};

use crate::callbacks::safe_answer;
use crate::classify::Passing;
use crate::decode::{parsed, unbase64, unhex};
use crate::fault::{Fault, refusal};
use crate::module::{CHECK_TIME, ConnectorModule};
use crate::outside::{Raw, Reading};
use crate::queries::{CallbacksDue, Claim, GiveUpMatching, InboundDone, InboundRow, Settle};
use crate::records::{locked, uuid};
use crate::send::millis;
use crate::statements::Wanted;
use crate::{
    ConnectorCallState as State, ConnectorError, ConnectorHandleCallbackRequest,
    ConnectorInboundAnswer, ConnectorInboundCallback,
};

/// The time before `answer_by` at which the safe answer leaves (`CNX-046`).
const MARGIN_MS: i64 = 200;
/// How long a callback is held for one hand-over.
const LEASE: Duration = Duration::from_secs(30);

struct Held {
    connector: String,
    name: String,
    callback_ref: String,
    raw_hash: String,
    owner: String,
    call: Option<RowId>,
    sealed: Option<Vec<String>>,
    received_at: i64,
}

impl ConnectorModule {
    /// Hands every callback that is due to its owner, up to `limit`, and gives up looking for
    /// the call of those that have waited too long.
    ///
    /// # Errors
    /// An unavailable database.
    pub async fn hand_callbacks(
        &self,
        ctx: &mut Context,
        limit: i64,
    ) -> Result<(), Refusal<ConnectorError>> {
        let now = self.now();
        let due = ctx.read_boxed(|rx| {
            Box::pin(async move { Ok::<_, Fault>(rx.all::<CallbacksDue>((now, limit)).await?) })
        });
        for (id,) in due.await.map_err(refusal)? {
            self.hand_one(ctx, id, None).await.map_err(refusal)?;
        }
        self.unmatched(ctx, limit).await.map_err(refusal)
    }

    async fn unmatched(&self, ctx: &mut Context, limit: i64) -> Result<(), Fault> {
        let wait = self.ports().settings().match_wait;
        let before = self.now().earlier(wait);
        let boundary = Boundary::new("connector.Unmatched", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.HandCallback"), |tx| {
            Box::pin(async move {
                for (id, connector) in tx.all::<GiveUpMatching>((before, limit)).await? {
                    self.open_item(tx, &connector, "reference_unknown", &uuid(id))
                        .await?;
                }
                Ok::<_, Fault>(())
            })
        });
        done.await
    }

    /// The row, if this caller may hand it over now, and otherwise why not.
    async fn claim(&self, ctx: &mut Context, id: RowId) -> Result<(Option<Held>, String), Fault> {
        let now = self.now();
        let until = now.later(LEASE);
        let boundary = Boundary::new("connector.Claim", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.HandCallback"), |tx| {
            Box::pin(async move {
                let word = tx.optional::<Claim>((id, now, until)).await?;
                let word = word.ok_or(Fault::Damaged)?.0;
                if word != "claimed" {
                    return Ok::<_, Fault>((None, word));
                }
                let row = tx.optional::<InboundRow>((id,)).await?;
                let held = row.map(|r| Held {
                    connector: r.0,
                    name: r.1,
                    callback_ref: r.2,
                    raw_hash: r.3,
                    owner: r.4,
                    call: r.5,
                    sealed: r.6,
                    received_at: r.7,
                });
                Ok((held, word))
            })
        });
        done.await
    }

    /// The content of a waiting callback, read again from its sealed original (`CNX-085`).
    async fn read_again(&self, held: &Held) -> Option<ConnectorInboundCallback> {
        let program = self.ports().program(&held.connector)?;
        let raw = Raw {
            connector_id: held.connector.clone(),
            sealed_parts: held.sealed.clone()?,
            raw_hash: held.raw_hash.clone(),
            received_at: kit_ids::Instant::from_unix_millis(held.received_at).ok()?,
        };
        let read = tokio::time::timeout(CHECK_TIME, program.read_callback(raw)).await;
        match read.ok().flatten()? {
            Reading::Read(callbacks) => callbacks.into_iter().find(|c| {
                c.callback_ref.as_str() == held.callback_ref && c.name.as_str() == held.name
            }),
            Reading::Refused(_) | Reading::Unreadable => None,
        }
    }

    /// Hands one callback over; false if its content must be delivered again.
    pub(crate) async fn hand_one(
        &self,
        ctx: &mut Context,
        id: RowId,
        given: Option<&ConnectorInboundCallback>,
    ) -> Result<bool, Fault> {
        let (held, word) = self.claim(ctx, id).await?;
        let Some(held) = held else {
            // Gone, older, or waiting for its call: the content is not needed again.
            return Ok(matches!(word.as_str(), "gone" | "older" | "unmatched"));
        };
        let callback = match given {
            Some(callback) => Some(callback.clone()),
            None => self.read_again(&held).await,
        };
        let Some(callback) = callback else {
            self.finish(ctx, id, false).await?;
            return Ok(false);
        };
        self.apply_result(ctx, &held, &callback).await?;
        let answer = self.to_owner(&held, callback, CHECK_TIME).await;
        self.finish(ctx, id, answer.is_some()).await?;
        Ok(answer.is_some())
    }

    async fn to_owner(
        &self,
        held: &Held,
        callback: ConnectorInboundCallback,
        longest: Duration,
    ) -> Option<Option<ConnectorInboundAnswer>> {
        let receiver = self.ports().receiver(&held.owner)?;
        let call_id = match held.call {
            Some(call) => Some(parsed(&uuid(call)).ok()?),
            None => None,
        };
        let request = ConnectorHandleCallbackRequest {
            connector_id: parsed(&held.connector).ok()?,
            callback,
            call_id,
        };
        let waited = tokio::time::timeout(longest, receiver.take(request)).await;
        waited.ok().flatten().map(|response| response.answer)
    }

    async fn finish(&self, ctx: &mut Context, id: RowId, handled: bool) -> Result<(), Fault> {
        let now = self.now();
        let next = now.later(Duration::from_secs(1));
        let boundary = Boundary::new("connector.Finish", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.HandCallback"), |tx| {
            Box::pin(async move {
                Ok::<_, Fault>(tx.run::<InboundDone>((id, handled, now, next)).await?)
            })
        });
        done.await.map(drop)
    }

    /// The decision of the owner if it comes in time and is allowed to leave, otherwise the
    /// safe answer. A later decision is never sent (`CNX-046`, `CNX-047`).
    pub(crate) async fn decision(
        &self,
        ctx: &mut Context,
        id: RowId,
        callback: &ConnectorInboundCallback,
        over_gate: bool,
    ) -> Result<ConnectorInboundAnswer, Fault> {
        let name = callback.name.as_str();
        let safe = ConnectorInboundAnswer {
            callback_ref: callback.callback_ref.clone(),
            content_parts: vec![PersonalText::new(
                safe_answer(name).ok_or(Fault::Damaged)?.to_owned(),
            )],
            instruction: None,
            permit: None,
        };
        let (Some(held), _) = self.claim(ctx, id).await? else {
            return Ok(safe);
        };
        let latest = callback.answer_by.map_or(0, millis);
        let latest = latest.saturating_sub(MARGIN_MS);
        let left = latest.saturating_sub(millis(self.0.clock.now()));
        let left = u64::try_from(left).unwrap_or(0);
        let mut asked = callback.clone();
        // The key under which instruction and permit of the answer are made out.
        if asked.request_key.is_none() {
            asked.request_key = Some(parsed(&uuid(id))?);
        }
        let key = asked.request_key.clone();
        let answered = if left == 0 {
            None
        } else {
            self.to_owner(&held, asked, Duration::from_millis(left))
                .await
        };
        let in_time = millis(self.0.clock.now()) <= latest;
        self.finish(ctx, id, answered.is_some() && in_time).await?;
        let allowed = answered.flatten().filter(|answer| {
            let money = name == "AuthorisationRequested" && !declines(answer);
            let key = key.as_ref().map(kit_contract::UuidText::as_str);
            in_time && (!money || (over_gate && self.permitted_out(&held, key, answer)))
        });
        Ok(allowed.map_or(safe, |mut answer| {
            answer.callback_ref = callback.callback_ref.clone();
            answer
        }))
    }

    /// Whether instruction and permit stand beside an answer that lets money out.
    fn permitted_out(
        &self,
        held: &Held,
        key: Option<&str>,
        answer: &ConnectorInboundAnswer,
    ) -> bool {
        let text = |t: &Option<kit_contract::Base64>| t.as_ref().and_then(|t| unbase64(t.as_str()));
        let program = self.ports().program(&held.connector).map(|p| p.identity());
        let (Some(program), Some(key)) = (program, key) else {
            return false;
        };
        let (Some(instruction), Some(permit)) = (text(&answer.instruction), text(&answer.permit))
        else {
            return false;
        };
        let wanted = Wanted {
            program: &program,
            connector: &held.connector,
            operation: &held.name,
            request_key: key,
        };
        let trust = self.ports().trust();
        let now = self.0.clock.now();
        trust.order(wanted, &instruction, &permit, now).is_some()
    }

    /// A callback finishes a call only with the signed statement about exactly its instruction
    /// and permit (`CNX-023`); without one the owner and an enquiry or file decide.
    async fn apply_result(
        &self,
        ctx: &mut Context,
        held: &Held,
        callback: &ConnectorInboundCallback,
    ) -> Result<(), Fault> {
        let statement = callback.statement.as_ref();
        let statement = statement.and_then(|s| unbase64(s.as_str()));
        let program = self.ports().program(&held.connector).map(|p| p.identity());
        let (Some(id), Some(statement), Some(program)) = (held.call, statement, program) else {
            return Ok(());
        };
        let (statement, program) = (statement.as_str(), program.as_str());
        let boundary = Boundary::new("connector.ApplyResult", "store", Moment::BeforeChange);
        self.0.boundaries.step_boundary(boundary);
        let done = ctx.transaction_boxed(Cause::operation("connector.HandCallback"), |tx| {
            Box::pin(async move { self.settle_callback(tx, id, program, statement).await })
        });
        done.await
    }

    async fn settle_callback(
        &self,
        tx: &mut Tx<'_>,
        id: RowId,
        program: &str,
        statement: &str,
    ) -> Result<(), Fault> {
        let call = locked(tx, id).await?.ok_or(Fault::Damaged)?;
        let hash = |name: &str| call.json.optional(name).and_then(|h| unhex(&h));
        let (Some(instruction), Some(permit)) = (hash("instruction_hash"), hash("permit_hash"))
        else {
            return Ok(());
        };
        let connector = call.json.text("connector_id")?;
        let now = self.0.clock.now();
        let hashes = (&instruction[..], &permit[..]);
        let trust = self.ports().trust();
        let seen = trust.outcome(program, &connector, hashes, statement, now);
        let Some((result, reference)) = seen else {
            return Ok(());
        };
        let (state, class) = match result.write() {
            word if word == SeenResult::Executed.write() => (State::Done, "done"),
            word if word == SeenResult::NotExecuted.write() => (State::Refused, "refused"),
            _ => return Ok(()),
        };
        let update = match call.state {
            State::Sending | State::Accepted | State::Unknown => json!({
                "state": state.code(), "class": class, "external_ref": reference,
                "statement": statement, "evidence": "callback", "finished_at": millis(now),
                "next_attempt_at": millis(now), "enquired": 0}),
            other if other != state => {
                json!({"contradiction": class, "next_attempt_at": millis(now), "enquired": 0})
            }
            _ => return Ok(()),
        };
        tx.run::<Settle>((id, &update.to_string())).await?;
        Ok(())
    }
}

/// Whether an answer to a card request is exactly a refusal; anything else lets money out.
fn declines(answer: &ConnectorInboundAnswer) -> bool {
    let parts = answer.content_parts.iter();
    let text: String = parts.map(|p| p.reveal_for(&Passing).as_str()).collect();
    let value: Option<Value> = serde_json::from_str(&text).ok();
    value.is_some_and(|v| v.get("decision").and_then(Value::as_str) == Some("decline"))
}
