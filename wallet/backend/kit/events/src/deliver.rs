// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Bringing events to their subscribers.

use std::marker::PhantomData;
use std::pin::Pin;
use std::time::Duration;

use kit_db::{
    At, Cause, Context, Database, DbError, Deadline, Digest, Owner, Pace, Principal, Reason,
    Request, RowId, Trace,
};
use kit_ids::{CellId, Clock, Instant};

use crate::envelope::{Envelope, EventRow, of_row};
use crate::publish::Published;
use crate::queries::{
    FindEvents, ForgetEvents, OldestOpen, PassEvent, RefuseEvent, RunningSince, TakeDelivery,
};
use crate::settings::Settings;

/// How long a subscriber may take for one event.
const TIME_FOR_ONE: Duration = Duration::from_secs(10);
/// How long the taker of a subject keeps it without a sign of life. It is longer than one event
/// may take, so that nobody else delivers the same event meanwhile.
const HOLD: Duration = Duration::from_secs(30);
/// 1 s, 2 s, 4 s and so on up to 1 h between attempts.
const PACE: Pace = Pace::new(Duration::from_secs(1), Duration::from_secs(3600));

const TAKE: Cause = Cause::job("events.Deliver");
const NO_ANSWER: Reason = Reason::new("no_answer");
const UNREADABLE: Reason = Reason::new("unreadable_event");
const NO_SUBSCRIBER: Reason = Reason::new("no_subscriber");

/// The subscriber did not take the event over; it is tried again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Undelivered(pub Reason);

/// The work of a subscriber on one event.
pub type Delivering<'a> = Pin<Box<dyn Future<Output = Result<(), Undelivered>> + Send + 'a>>;

/// A receiver of events: a module of the same part, or the way to another part.
pub trait Subscriber: Send + Sync {
    /// Takes the event over. It may arrive again, also after it was taken over; an answer other
    /// than `Ok`, or none in time, brings it again.
    fn deliver<'a>(&'a self, ctx: &'a mut Context, envelope: &'a Envelope) -> Delivering<'a>;
}

/// What became of one subject that was taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Delivery {
    /// This many events were delivered.
    Done(usize),
    /// An event waits for its next attempt; the later ones of the subject wait too.
    Again {
        /// Why.
        reason: Reason,
    },
    /// The last attempt did not succeed. The event stands in the list of failed deliveries, and
    /// an alarm has to be raised.
    Failed {
        /// Who has not got the event.
        subscriber: String,
        /// The type of the event.
        kind: String,
        /// Why.
        reason: Reason,
    },
    /// Somebody else has taken the subject meanwhile; nothing was noted.
    Lost,
}

/// Delivers the events of one module. Any number of dispatchers may run at the same time, in one
/// program or in several.
pub struct Dispatcher<'a, E> {
    database: &'a Database,
    clock: &'a dyn Clock,
    cell: CellId,
    settings: Settings,
    subscribers: &'a [(&'static str, &'a dyn Subscriber)],
    events: PhantomData<fn() -> E>,
}

/// A subject that this dispatcher holds.
struct Held {
    subscriber: String,
    subject: String,
    passed: i64,
    wanted: i64,
    attempts: u32,
    fence: i64,
}

impl<'a, E: Published> Dispatcher<'a, E> {
    /// A dispatcher for these subscribers, by the names in
    /// [`Published::SUBSCRIPTIONS`]. Events for others are left to other dispatchers.
    #[must_use]
    pub fn new(
        database: &'a Database,
        clock: &'a dyn Clock,
        cell: CellId,
        settings: Settings,
        subscribers: &'a [(&'static str, &'a dyn Subscriber)],
    ) -> Self {
        Self {
            database,
            clock,
            cell,
            settings,
            subscribers,
            events: PhantomData,
        }
    }

    /// Takes one subject with undelivered events and delivers them in order, at most 16.
    /// `None` means that nothing is due.
    ///
    /// # Errors
    /// Every `DbError`. What was delivered but not noted is delivered again.
    pub async fn deliver_next(&self) -> Result<Option<Delivery>, DbError> {
        let mut ctx = self.context(Trace::new([0; 16]), Digest::new([0; 32]))?;
        let Some(held) = self.take(&mut ctx).await? else {
            return Ok(None);
        };
        let kinds = E::SUBSCRIPTIONS
            .iter()
            .find(|entry| entry.subscriber == held.subscriber)
            .map_or(&[][..], |entry| entry.kinds);
        let wanted = (held.subject.as_str(), held.passed, kinds);
        let events: Vec<EventRow> = ctx
            .read_boxed(|rx| Box::pin(rx.all::<FindEvents<E::Module>>(wanted)))
            .await?;
        let Some(last) = events.last().map(|row| row.2) else {
            // Written by a program that still had this subscription.
            let passed = self.pass(&mut ctx, &held, held.wanted, None).await?;
            return Ok(Some(if passed {
                Delivery::Done(0)
            } else {
                Delivery::Lost
            }));
        };
        let mut attempts = held.attempts;
        for (done, row) in (0_usize..).zip(&events) {
            if let Err(reason) = self.try_once(&held, attempts, row).await? {
                return self.refuse(&mut ctx, &held, attempts, row, reason).await;
            }
            let goes_on = (row.2 != last).then(|| At(self.clock.now()).later(HOLD));
            if !self.pass(&mut ctx, &held, row.2, goes_on).await? {
                return Ok(Some(Delivery::Lost));
            }
            attempts = 1;
            if row.2 == last {
                return Ok(Some(Delivery::Done(done.saturating_add(1))));
            }
        }
        Ok(Some(Delivery::Done(events.len())))
    }

    /// The time up to which this subscriber has every event of the module. What waits for its
    /// next attempt, or has failed, holds it back.
    ///
    /// # Errors
    /// Every `DbError`; then nothing is known.
    pub async fn delivered_up_to(&self, subscriber: &str) -> Result<Instant, DbError> {
        let mut ctx = self.context(Trace::new([0; 16]), Digest::new([0; 32]))?;
        // Two looks, in this order: a change that ends between them shows its events in the
        // second one, and a later change has a later time.
        let running = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<RunningSince<E::Module>>(())))
            .await?;
        let oldest = ctx
            .read_boxed(|rx| Box::pin(rx.optional::<OldestOpen<E::Module>>((subscriber,))))
            .await?;
        let (Some((running,)), Some((oldest,))) = (running, oldest) else {
            return Err(DbError::Unavailable);
        };
        // What began then is missing itself, so the time ends before it.
        let first = oldest.map_or(running, |oldest| oldest.min(running));
        Ok(first.earlier(Duration::from_millis(1)).0)
    }

    /// Removes events whose retention is over and that every subscriber has. Returns how many;
    /// 1000 or more mean that there may be others.
    ///
    /// # Errors
    /// Every `DbError`.
    pub async fn forget_past(&self) -> Result<usize, DbError> {
        let past = At(self.clock.now()).earlier(self.settings.retention());
        let mut ctx = self.context(Trace::new([0; 16]), Digest::new([0; 32]))?;
        ctx.transaction_boxed(Cause::job("events.Forget"), |tx| {
            Box::pin(async move {
                let removed = tx.take::<ForgetEvents<E::Module>>((past,)).await?;
                Ok(removed.len())
            })
        })
        .await
    }

    /// A context of its own for each event: its trace and the hash of its data, so that the
    /// causes of the subscriber lead back to the request that wrote the event.
    fn context(&self, trace: Trace, hash: Digest) -> Result<Context, DbError> {
        let request = Request {
            trace,
            hash,
            principal: Principal::parse(<E::Module as Owner>::MODULE.name())?,
        };
        Ok(Context::new(
            self.database,
            Deadline::after(TIME_FOR_ONE),
            request,
        ))
    }

    async fn take(&self, ctx: &mut Context) -> Result<Option<Held>, DbError> {
        let names: Vec<&str> = self.subscribers.iter().map(|(name, _)| *name).collect();
        let now = At(self.clock.now());
        let values = (names.as_slice(), now, now.later(HOLD));
        let taken = ctx
            .transaction_boxed(TAKE, |tx| {
                Box::pin(tx.take::<TakeDelivery<E::Module>>(values))
            })
            .await?;
        Ok(taken.into_iter().next().map(
            |(subscriber, subject, passed, wanted, attempts, fence)| Held {
                subscriber,
                subject,
                passed,
                wanted,
                attempts: u32::try_from(attempts).unwrap_or(u32::MAX),
                fence,
            },
        ))
    }

    /// Hands one event to its subscriber. An attempt after the last one is not made: the
    /// attempts before it ended without a word, for example with their program.
    async fn try_once(
        &self,
        held: &Held,
        attempts: u32,
        row: &EventRow,
    ) -> Result<Result<(), Reason>, DbError> {
        if attempts > self.settings.max_attempts() {
            return Ok(Err(NO_ANSWER));
        }
        let Some(envelope) = of_row(self.cell, E::SOURCE, &held.subject, row) else {
            return Ok(Err(UNREADABLE));
        };
        let known = self
            .subscribers
            .iter()
            .find(|(name, _)| *name == held.subscriber);
        let Some((_, subscriber)) = known else {
            return Ok(Err(NO_SUBSCRIBER));
        };
        let mut ctx = self.context(row.4, row.7)?;
        let deadline = ctx.deadline();
        let answer = deadline
            .limit(subscriber.deliver(&mut ctx, &envelope))
            .await;
        Ok(match answer {
            Ok(Ok(())) => Ok(()),
            Ok(Err(Undelivered(reason))) => Err(reason),
            Err(_) => Err(NO_ANSWER),
        })
    }

    async fn pass(
        &self,
        ctx: &mut Context,
        held: &Held,
        sequence: i64,
        held_until: Option<At>,
    ) -> Result<bool, DbError> {
        let values = (
            held.subscriber.as_str(),
            held.subject.as_str(),
            held.fence,
            sequence,
            held_until,
        );
        self.renew(ctx)?
            .transaction_boxed(TAKE, |tx| Box::pin(tx.run::<PassEvent<E::Module>>(values)))
            .await
            .map(|rows| rows == 1)
    }

    async fn refuse(
        &self,
        ctx: &mut Context,
        held: &Held,
        attempts: u32,
        row: &EventRow,
        reason: Reason,
    ) -> Result<Option<Delivery>, DbError> {
        let now = At(self.clock.now());
        let is_last = attempts >= self.settings.max_attempts();
        let again = (!is_last).then(|| now.later(PACE.after(attempts)));
        let event: RowId = row.0;
        let values = (
            held.subscriber.as_str(),
            held.subject.as_str(),
            held.fence,
            event,
            row.1.as_str(),
            reason.as_str(),
            again,
            is_last.then_some(now),
        );
        let noted = self
            .renew(ctx)?
            .transaction_boxed(TAKE, |tx| {
                Box::pin(tx.run::<RefuseEvent<E::Module>>(values))
            })
            .await?;
        Ok(Some(match (noted, is_last) {
            (0, _) => Delivery::Lost,
            (_, false) => Delivery::Again { reason },
            (_, true) => Delivery::Failed {
                subscriber: held.subscriber.clone(),
                kind: row.1.clone(),
                reason,
            },
        }))
    }

    /// The time of the subscriber must not shorten the time for the note about it.
    fn renew<'c>(&self, ctx: &'c mut Context) -> Result<&'c mut Context, DbError> {
        *ctx = self.context(ctx.request().trace, ctx.request().hash)?;
        Ok(ctx)
    }
}
