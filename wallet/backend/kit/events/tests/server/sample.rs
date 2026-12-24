// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A module with two events, and a subscriber that changes its own data for each.

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use kit_db::{Cause, Context, Database, DbError, Reason};
use kit_events::{
    Definer, Delivering, Delivery, Dispatcher, Envelope, Published, Sender, Settings, Subscriber,
    Subscription, Undelivered, Value, receive, write,
};
use kit_ids::{CellId, FixedClock, Instant, MovementId, SeededRandom};

use crate::modules::{Other, Sample};

kit_db::shared_queries! {
    list = effects;
    /// Adds a row for each time that an event has an effect.
    write AddEffect = "tests/server/queries/add_effect.sql": (i64) -> ();
}

/// The events of the module `sample`.
#[derive(Debug, Clone, Copy)]
pub(crate) enum SampleEvent {
    Moved(i64),
    Closed,
}

impl Published for SampleEvent {
    type Module = Sample;
    const SOURCE: &'static str = "samples";
    const KINDS: &'static [&'static str] = &["sample.moved.v1", "sample.closed.v1"];
    const SUBSCRIPTIONS: &'static [Subscription] = &[
        Subscription {
            subscriber: "other",
            kinds: &["sample.moved.v1", "sample.closed.v1"],
        },
        Subscription {
            subscriber: "stream",
            kinds: &["sample.closed.v1"],
        },
    ];

    fn kind(&self) -> &'static str {
        match self {
            Self::Moved(_) => "sample.moved.v1",
            Self::Closed => "sample.closed.v1",
        }
    }

    fn data(&self) -> Value {
        let amount = match self {
            Self::Moved(amount) => *amount,
            Self::Closed => 0,
        };
        Value::Object([("amount".to_owned(), amount.into())].into_iter().collect())
    }
}

/// The sample module by its two names.
pub(crate) const SAMPLES: Definer<'static> = Definer {
    module: "samples",
    schema: "sample",
};

pub(crate) const START: i64 = 1_790_000_000_000;

pub(crate) fn clock() -> FixedClock {
    FixedClock::new(Instant::from_unix_millis(START).unwrap())
}

/// Moves the clock to so many seconds after its start.
pub(crate) fn set(clock: &FixedClock, seconds: i64) {
    let millis = START.saturating_add(seconds.saturating_mul(1000));
    clock.set(Instant::from_unix_millis(millis).unwrap());
}

pub(crate) fn cell(number: u64) -> CellId {
    CellId::new(&clock(), &SeededRandom::new(number))
}

pub(crate) fn subject(number: u64) -> MovementId {
    MovementId::new(&clock(), &SeededRandom::new(number))
}

pub(crate) async fn write_events(
    ctx: &mut Context,
    subject: MovementId,
    events: &[SampleEvent],
) -> Result<Vec<i64>, DbError> {
    ctx.transaction_boxed(Cause::operation("sample.Move"), |tx| {
        Box::pin(async move {
            let mut numbers = Vec::new();
            for event in events {
                numbers.push(write(tx, subject, event).await?.sequence);
            }
            Ok(numbers)
        })
    })
    .await
}

const NOT_NOW: Reason = Reason::new("not_now");

/// The module `other` as a subscriber. Each event has one effect in its data.
#[derive(Default)]
pub(crate) struct OtherModule {
    /// How many of the next deliveries it refuses.
    pub(crate) refuses: AtomicU32,
    /// How many of the next deliveries never get an answer, after their effect.
    pub(crate) falls_silent: AtomicU32,
    /// How many deliveries it has seen.
    pub(crate) seen: AtomicU32,
}

fn one_less(counter: &AtomicU32) -> bool {
    let less = |left: u32| left.checked_sub(1);
    counter
        .try_update(Ordering::Relaxed, Ordering::Relaxed, less)
        .is_ok()
}

impl Subscriber for OtherModule {
    fn deliver<'a>(&'a self, ctx: &'a mut Context, envelope: &'a Envelope) -> Delivering<'a> {
        Box::pin(async move {
            self.seen.fetch_add(1, Ordering::Relaxed);
            if one_less(&self.refuses) {
                return Err(Undelivered(NOT_NOW));
            }
            let sender = Sender::new(cell(1), &[SAMPLES]);
            let news = sender.accept(envelope.clone()).unwrap();
            let number = envelope.sequence();
            let cause = Cause::event("other.OnSample");
            let handled = receive(ctx, Other, &news, cause, |tx| {
                Box::pin(async move { tx.run::<AddEffect<Other>>((number,)).await })
            });
            let handled: Result<_, DbError> = handled.await;
            handled.map_err(|_| Undelivered(Reason::new("database")))?;
            if one_less(&self.falls_silent) {
                std::future::pending::<()>().await;
            }
            Ok(())
        })
    }
}

/// Delivers for one subscriber until nothing is due.
pub(crate) async fn deliver_all(
    database: &Database,
    clock: &FixedClock,
    name: &'static str,
    subscriber: &dyn Subscriber,
) -> Vec<Delivery> {
    let subscribers = [(name, subscriber)];
    let settings = Settings::new(3, Duration::from_hours(24 * 7)).unwrap();
    let dispatcher =
        Dispatcher::<SampleEvent>::new(database, clock, cell(1), settings, &subscribers);
    let mut results = Vec::new();
    while let Some(result) = dispatcher.deliver_next().await.unwrap() {
        results.push(result);
    }
    results
}

/// The numbers of the events that had an effect, in the order of the effects.
pub(crate) const EFFECTS: &str = "SELECT coalesce(string_agg(amount::text, ',' ORDER BY id), '')
    FROM other.items";
