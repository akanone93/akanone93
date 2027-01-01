// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A movement that may leave, one step at a time: the gate, the record, one sending, then only
//! enquiries, until a verdict is stored and booked (MOV-020 to MOV-029). Every step begins at
//! what the database holds, so that the program can end at any point.

use kit_db::{Cause, Context, Digest, RowId, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::MovementId;

use crate::booking::{REQUEST, key_bytes};
use crate::engine::{Fault, held_first, row};
use crate::events_out::publish_notice;
use crate::outbound::{Answer, Class, Departure, Request, Ruling, SendRules};
use crate::process::step;
use crate::queries::{Enquired, Judge, Leaving, RaiseAlert, Send, TellPending, Travel, Whole};
use crate::quote::code;
use crate::reason::registered;
use crate::stored::{Stored, load};
use crate::{Engine, MovementError, MovementState, Screened};

/// The cause of the steps of a movement on its way.
pub(crate) const JOB: &str = "movement.Resume";

/// Where a movement stands on its way.
pub(crate) struct Way {
    pub(crate) deadline_ms: i64,
    /// Until when it may leave.
    until_ms: Option<i64>,
    pub(crate) sent: Option<Sent>,
}

/// The recorded request.
#[derive(Clone)]
pub(crate) struct Sent {
    pub(crate) connector: String,
    pub(crate) key: [u8; 16],
    pub(crate) at_ms: i64,
    next_ms: i64,
    enquiries: usize,
    /// The verdict, once there is one, and whether it rests on "not known".
    verdict: Option<(bool, bool)>,
}

async fn way(tx: &mut Tx<'_>, id: MovementId) -> Result<Option<Way>, Fault> {
    let ids = [row(id.to_bytes())];
    let found = tx.all::<Travel>((&ids,)).await?.pop();
    let Some(found) = found else {
        return Ok(None);
    };
    let (_, _, deadline_ms, connector, key, sent_ms, _, next, count, done, _, source, until_ms) =
        found;
    let sent = match (connector, key, sent_ms, next, count) {
        (Some(connector), Some(key), Some(sent_ms), Some(next_ms), Some(count)) => Some(Sent {
            connector,
            key: *key.as_bytes(),
            at_ms: sent_ms,
            next_ms,
            enquiries: usize::try_from(count).map_err(|_| Fault::Damaged("enquiries"))?,
            verdict: done.map(|done| (done, source.as_deref() == Some("not_known"))),
        }),
        (None, ..) => None,
        _ => return Err(Fault::Damaged("request")),
    };
    Ok(Some(Way {
        deadline_ms,
        until_ms,
        sent,
    }))
}

/// Why a movement failed: nothing was ever received, or the external system refused.
fn why(not_known: bool) -> Result<String, Fault> {
    Ok(if not_known {
        registered(&MovementError::NetworkUnavailable)
    } else {
        registered(&MovementError::NetworkRefused {
            network_reason: code("refused")?,
        })
    })
}

async fn alert(tx: &mut Tx<'_>, id: MovementId, kind: &str, now: i64) -> Result<(), Fault> {
    tx.optional::<RaiseAlert>((row(id.to_bytes()), kind, now))
        .await?;
    Ok(())
}

impl Engine {
    pub(crate) async fn way_of(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
    ) -> Result<Option<Way>, Fault> {
        way(tx, id).await
    }

    pub(crate) fn send_rules(&self, stored: &Stored) -> Option<SendRules> {
        let movement = &stored.movement;
        let kind = movement.movement_type.as_str();
        self.parts
            .configuration
            .sending(kind, movement.amount.currency())
    }

    /// Goes one step further with a movement that may leave or has left; nothing for another.
    pub(crate) async fn onward(&self, ctx: &mut Context, id: MovementId) -> Result<(), Fault> {
        let Some((stored, way)) = self.where_is(ctx, id).await? else {
            return Ok(());
        };
        let state = stored.movement.state;
        let now = self.now();
        let open = matches!(
            state,
            MovementState::Authorised | MovementState::Dispatched | MovementState::Pending
        );
        if !open || !held_first(&stored) {
            return Ok(());
        }
        self.whole(ctx, id).await?;
        if stored.service.is_some() {
            return Box::pin(self.serve(ctx, &stored, way.deadline_ms)).await;
        }
        let until = way.until_ms.unwrap_or(i64::MIN);
        if state == MovementState::Authorised && way.sent.is_none() && now >= until {
            // MOV-113: it could not leave in time, and it never leaves later.
            return self.give_up(ctx, &stored, why(true)?).await;
        }
        let verdict = way.sent.as_ref().and_then(|sent| sent.verdict);
        let mut prolonged = Ok(());
        if now >= way.deadline_ms && verdict.is_none() {
            self.warn(ctx, id, "deadline").await?;
            // The hold never ends by time, so a failure here stops no other step.
            let step = self.send_rules(&stored).map(|rules| rules.deadline_ms);
            prolonged = self.prolong(ctx, &stored, way.deadline_ms, step).await;
        }
        let went = match (state, &way.sent) {
            (MovementState::Authorised, _) => self.depart(ctx, &stored, until).await,
            (_, None) => Err(Fault::Damaged("request")),
            (_, Some(sent)) => self.follow(ctx, &stored, sent).await,
        };
        went.and(prolonged)
    }

    /// Stops the step of an open movement whose reserved money or counters were ended behind
    /// the engine, and tells staff, so that nothing is paid or given back twice.
    pub(crate) async fn whole(&self, ctx: &mut Context, id: MovementId) -> Result<(), Fault> {
        let asked = (row(id.to_bytes()), self.now());
        self.boundaries
            .step_boundary(Boundary::new(JOB, "whole", Moment::BeforeChange));
        let found = ctx
            .transaction_boxed(Cause::job(JOB), |tx| {
                Box::pin(async move { Ok::<_, Fault>(tx.optional::<Whole>(asked).await?) })
            })
            .await?;
        match found {
            Some((true,)) => Ok(()),
            _ => Err(Fault::Damaged("reservation of a movement")),
        }
    }

    pub(crate) async fn where_is(
        &self,
        ctx: &mut Context,
        id: MovementId,
    ) -> Result<Option<(Stored, Way)>, Fault> {
        self.boundaries.step_boundary(Boundary::new(
            "movement.Get",
            "where_is",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation("movement.Get"), |tx| {
            Box::pin(async move {
                let Some(way) = way(tx, id).await? else {
                    return Ok(None);
                };
                let stored = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
                Ok::<_, Fault>(Some((stored, way)))
            })
        })
        .await
    }

    pub(crate) async fn warn(
        &self,
        ctx: &mut Context,
        id: MovementId,
        kind: &str,
    ) -> Result<(), Fault> {
        let now = self.now();
        self.boundaries
            .step_boundary(Boundary::new(JOB, "warn", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::job(JOB), |tx| Box::pin(alert(tx, id, kind, now)))
            .await
    }

    /// What may still leave: the payee and the route, if nothing speaks against the sending
    /// now. Nothing has left before and the money stays reserved while it waits.
    async fn ready(
        &self,
        tx: &mut Tx<'_>,
        stored: &Stored,
        until_ms: i64,
    ) -> Result<Option<(Departure, SendRules)>, Fault> {
        let id = stored.movement.movement_id;
        if let Err(fault) = self.live(tx, id).await {
            if !matches!(fault, Fault::Ended(_) | Fault::EndsUnknown) {
                return Err(fault);
            }
            alert(tx, id, "ended", self.now()).await?;
            return Ok(None);
        }
        let Some(rules) = self.send_rules(stored) else {
            return Ok(None);
        };
        let amount = stored.movement.received;
        let Some((route, _)) = rules.choose(amount.minor_units()) else {
            return Ok(None);
        };
        let account = kit_ids::OutsideAccountId::from_bytes(*stored.destination.as_bytes());
        let account = account.map_err(|_| Fault::Damaged("account"))?;
        let kind = stored.movement.movement_type.as_str();
        if self.abroad_as_quoted(tx, stored).await.is_err() {
            alert(tx, id, "mismatch", self.now()).await?;
            return Ok(None);
        }
        let payee = self.payee_of(tx, kind, stored.party, account).await?;
        let Some(payee) = payee else {
            return Ok(None);
        };
        // The payee must still be the one that was confirmed, and still pass screening.
        let (content, _) = {
            let to = crate::engine::Receiver {
                owner: stored.party,
                account: payee.account.clone(),
                name: payee.name.clone(),
                counterparty: account.to_string(),
                limits: None,
            };
            self.written(tx, stored, &to).await?
        };
        if !self.confirmed(tx, &content, stored.approval_hash).await?
            || self.screening(tx, stored).await? != Screened::Clear
        {
            alert(tx, id, "mismatch", self.now()).await?;
            return Ok(None);
        }
        let departure = Departure {
            movement: id,
            connector: route.connector.clone(),
            amount,
            payee,
            until_ms,
        };
        Ok(Some((departure, rules)))
    }

    async fn depart(&self, ctx: &mut Context, stored: &Stored, until_ms: i64) -> Result<(), Fault> {
        let Some(outbound) = &self.outbound else {
            return Ok(());
        };
        if !self.learn_ends(ctx).await? {
            return Ok(());
        }
        self.boundaries
            .step_boundary(Boundary::new(JOB, "depart", Moment::BeforeChange));
        let ready = ctx
            .transaction_boxed(Cause::job(JOB), |tx| {
                Box::pin(self.ready(tx, stored, until_ms))
            })
            .await?;
        let Some((departure, rules)) = ready else {
            return Ok(());
        };
        // No permission, or a gate that does not answer: nothing leaves.
        let permission = match outbound.gate.permit(&departure).await {
            Ok(Some(Ruling::Permitted(permission))) => permission,
            Ok(Some(Ruling::Refused)) => {
                // MOV-112: this confirmation is not asked about again.
                let refused = registered(&MovementError::PermitRefused { reference: None });
                return self.give_up(ctx, stored, refused).await;
            }
            Ok(None) | Err(_) => return Ok(()),
        };
        if permission.not_after_ms > until_ms {
            return self.warn(ctx, departure.movement, "mismatch").await;
        }
        let now = self.now();
        let chosen = rules.choose(departure.amount.minor_units());
        let Some((route, reason)) = chosen.filter(|_| permission.not_after_ms > now) else {
            return Ok(());
        };
        let first = rules.enquiry_after(0).ok_or(Fault::Damaged("schedule"))?;
        let id = departure.movement;
        let request = Request {
            movement: id,
            connector: &departure.connector,
            request_key: key_bytes(id, REQUEST),
        };
        let ids = [
            row(id.to_bytes()),
            RowId::new(request.request_key),
            RowId::new(permission.instruction),
            RowId::new(permission.permit),
        ];
        let numbers = [
            permission.not_after_ms,
            now,
            route.not_found_after_ms,
            route.kept_for_ms,
            now.saturating_add(first),
        ];
        self.point()?;
        let cause = Self::proven(
            Cause::job(JOB),
            kit_db::ProofClass::Person,
            stored.approval_hash,
        );
        let (ids, numbers, connector) = (&ids, &numbers, departure.connector.as_str());
        self.boundaries.step_boundary(Boundary::new(
            "movement.Send",
            "depart",
            Moment::BeforeChange,
        ));
        let recorded = ctx
            .transaction_boxed(cause, |tx| {
                Box::pin(async move {
                    let sent = tx
                        .optional::<Send>((ids, connector, reason, numbers))
                        .await?;
                    Ok::<_, Fault>(sent == Some((true,)))
                })
            })
            .await?;
        // Another task was first: the request is sent by that one only.
        if !recorded {
            return Ok(());
        }
        self.point()?;
        self.boundaries.step_boundary(Boundary::new(
            "movement.Send",
            "depart",
            Moment::BeforeSending,
        ));
        let answer = outbound.network.send(request, &departure, permission).await;
        self.point()?;
        self.hear(ctx, id, "answer", answer.ok()).await
    }

    /// Tells the customer once that a payment waits longer than usual (MOV-091), in one
    /// transaction with the note that it was told.
    async fn tell_waiting(&self, ctx: &mut Context, id: MovementId) -> Result<(), Fault> {
        let age = self.parts.configuration.pending_notice_ms();
        let asked = (row(id.to_bytes()), age.clamp(10_000, 3_600_000), self.now());
        self.boundaries
            .step_boundary(Boundary::new(JOB, "tell_waiting", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::job(JOB), |tx| {
            Box::pin(async move {
                let told = tx.optional::<TellPending>(asked).await?;
                if told == Some((true,)) {
                    let stored = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
                    publish_notice(tx, &stored).await?;
                }
                Ok::<_, Fault>(())
            })
        })
        .await
    }

    /// After the record only enquiries follow (MOV-023, MOV-024).
    async fn follow(&self, ctx: &mut Context, stored: &Stored, sent: &Sent) -> Result<(), Fault> {
        let id = stored.movement.movement_id;
        if let Some((done, not_known)) = sent.verdict {
            let failed = (!done).then(|| why(not_known)).transpose()?;
            return self.book(ctx, stored, failed).await;
        }
        self.tell_waiting(ctx, id).await?;
        let now = self.now();
        let age = self.send_rules(stored).map(|rules| rules.unknown_alert_ms);
        if age.is_some_and(|age| now.saturating_sub(sent.at_ms) >= age) {
            self.warn(ctx, id, "unknown").await?;
        }
        let Some(outbound) = self.outbound.as_ref().filter(|_| now >= sent.next_ms) else {
            return Ok(());
        };
        let request = Request {
            movement: id,
            connector: &sent.connector,
            request_key: sent.key,
        };
        let answer = outbound.network.enquire(request).await;
        self.point()?;
        self.hear(ctx, id, "enquiry", answer.ok()).await
    }

    /// Stores what an answer means; the database decides it. Silence and everything that is
    /// not clear leaves the movement `pending`.
    pub(crate) async fn judge(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        source: &str,
        answer: &Answer,
    ) -> Result<String, Fault> {
        let class = match answer.class {
            Class::Done => "done",
            Class::Refused => "refused",
            Class::Accepted => "accepted",
            Class::Unknown => "unknown",
            Class::NotKnown => "not_known",
        };
        let reference = answer.network_ref.as_deref();
        // A reference in a form that cannot be shown is not kept.
        let reference = reference.filter(|text| code(text).is_ok());
        let judged = tx
            .optional::<Judge>((
                row(id.to_bytes()),
                source,
                class,
                &answer.connector,
                RowId::new(answer.request_key),
                answer.amount.minor_units(),
                answer.amount.currency().code(),
                reference,
                Digest::new(answer.proof),
                self.now(),
            ))
            .await?;
        judged
            .map(|(judged,)| judged)
            .ok_or(Fault::Damaged("answer"))
    }

    async fn hear(
        &self,
        ctx: &mut Context,
        id: MovementId,
        source: &'static str,
        answer: Option<Answer>,
    ) -> Result<(), Fault> {
        let answer = answer.as_ref();
        self.boundaries
            .step_boundary(Boundary::new(JOB, "hear", Moment::BeforeChange));
        ctx.transaction_boxed(Cause::job(JOB), |tx| {
            Box::pin(self.heard(tx, id, source, answer))
        })
        .await?;
        self.point()?;
        let Some((stored, way)) = self.where_is(ctx, id).await? else {
            return Ok(());
        };
        match way.sent.as_ref().and_then(|sent| sent.verdict) {
            Some((done, not_known)) if stored.movement.final_at.is_none() => {
                let failed = (!done).then(|| why(not_known)).transpose()?;
                self.book(ctx, &stored, failed).await
            }
            _ => Ok(()),
        }
    }

    async fn heard(
        &self,
        tx: &mut Tx<'_>,
        id: MovementId,
        source: &str,
        answer: Option<&Answer>,
    ) -> Result<(), Fault> {
        let judged = match answer {
            Some(answer) => self.judge(tx, id, source, answer).await?,
            None => "waiting".to_owned(),
        };
        if judged == "done" || judged == "refused" {
            return Ok(());
        }
        let stored = load(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        let way = way(tx, id).await?.ok_or(Fault::Damaged("movement"))?;
        let Some(sent) = way.sent.filter(|sent| sent.verdict.is_none()) else {
            return Ok(());
        };
        let rules = self.send_rules(&stored);
        let asked = sent
            .enquiries
            .saturating_add(usize::from(source == "enquiry"));
        let pause = rules.and_then(|rules| rules.enquiry_after(asked));
        let next = pause.map_or(sent.next_ms, |pause| self.now().saturating_add(pause));
        if source == "enquiry" {
            tx.optional::<Enquired>((row(id.to_bytes()), next)).await?;
        }
        if stored.movement.state == MovementState::Dispatched {
            let change = (MovementState::Dispatched, MovementState::Pending);
            step(tx, id, change, None, self.now()).await?;
            self.announce(tx, id).await?;
        }
        Ok(())
    }

    /// Goes on with every movement that may leave or has left, the oldest first. One that
    /// fails does not stop those behind it.
    pub(crate) async fn send_due(&self, ctx: &mut Context, page: u16) -> Result<(), Fault> {
        let (mut after, mut last, mut first) = (i64::MIN, row([0; 16]), None);
        loop {
            let asked = (i64::from(page.max(1)), after, last);
            let open = ctx
                .read_boxed(|rx| Box::pin(rx.all::<Leaving>(asked)))
                .await?;
            let Some(&(id, created)) = open.last() else {
                break;
            };
            (after, last) = (created, id);
            for (id, _) in open {
                let id = MovementId::from_bytes(*id.as_bytes());
                let gone = match id {
                    Ok(id) => self.onward(ctx, id).await,
                    Err(_) => Err(Fault::Damaged("movement")),
                };
                first = first.or(gone.err());
            }
        }
        first.map_or(Ok(()), Err)
    }
}
