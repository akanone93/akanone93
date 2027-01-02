// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Events arrive in order and have one effect, whoever stops in between.

use std::sync::atomic::Ordering;
use std::time::Duration;

use kit_db::{Cause, DbError};
use kit_events::{Delivery, Dispatcher, Settings, Subscriber, repeat_all};

use crate::harness::{context, migrated};
use crate::modules::Sample;
use crate::sample::SampleEvent::{Closed, Moved};
use crate::sample::{
    EFFECTS, OtherModule, SampleEvent, cell, clock, deliver_all, set, subject, write_events,
};

// Verifies: ARC-072. A measurement with a generous bound, from the commit to the effect in the
// receiving module. The app stream is not built, and the load test is open.
#[tokio::test]
async fn each_of_twenty_events_reaches_a_module_within_a_second() {
    let database = migrated().await;
    let kept = database.open("part_one");
    let (clock, other) = (clock(), OtherModule::default());
    for number in 1..=20 {
        write_events(&mut context(&kept), subject(number), &[Moved(1)])
            .await
            .unwrap();
        let delivery = deliver_all(&kept, &clock, "other", &other);
        let results = tokio::time::timeout(Duration::from_secs(1), delivery).await;
        assert_eq!(results.unwrap(), [Delivery::Done(1)]);
    }
}

// Verifies: ARC-021.
#[tokio::test]
async fn events_of_a_subject_arrive_in_order_and_once() {
    let database = migrated().await;
    let kept = database.open("part_one");
    let (clock, other) = (clock(), OtherModule::default());
    let events = [Moved(5), Moved(6), Closed];
    write_events(&mut context(&kept), subject(1), &events)
        .await
        .unwrap();
    let results = deliver_all(&kept, &clock, "other", &other).await;
    assert_eq!(results, [Delivery::Done(3)]);
    assert_eq!(database.ask(EFFECTS), "1,2,3");
    assert_eq!(deliver_all(&kept, &clock, "other", &other).await, []);

    // The second subscriber wants only the last type.
    let stream = OtherModule::default();
    let results = deliver_all(&kept, &clock, "stream", &stream).await;
    assert_eq!(results, [Delivery::Done(1)]);
    assert_eq!(database.ask(EFFECTS), "1,2,3", "a repeat has no effect");

    let causes = "SELECT count(DISTINCT c.trace), min(c.op) FROM other.items i
        JOIN kit.causes c ON c.id = i.cause_id JOIN sample.kit_outbox o ON o.trace = c.trace";
    assert_eq!(
        database.ask(causes),
        "1|other.OnSample",
        "the trace goes on"
    );
}

// Verifies: ARC-021.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stop_at_any_point_leads_to_one_effect() {
    let database = migrated().await;
    let (one, two) = (database.open("part_one"), database.open("part_one"));
    let clock = clock();
    write_events(&mut context(&one), subject(1), &[Moved(5), Moved(6)])
        .await
        .unwrap();

    // The first instance stops after the effect, before it could note the delivery.
    let other = OtherModule::default();
    other.falls_silent.store(1, Ordering::Relaxed);
    let stopped = tokio::time::timeout(
        Duration::from_millis(500),
        deliver_all(&one, &clock, "other", &other),
    );
    assert!(stopped.await.is_err(), "it was dropped while it waited");
    assert_eq!(database.ask(EFFECTS), "1");

    // The second one leaves the subject alone until the first one has lost it.
    assert_eq!(deliver_all(&two, &clock, "other", &other).await, []);
    set(&clock, 29);
    assert_eq!(deliver_all(&two, &clock, "other", &other).await, []);
    set(&clock, 30);
    let results = deliver_all(&two, &clock, "other", &other).await;
    assert_eq!(results, [Delivery::Done(2)]);
    assert_eq!(other.seen.load(Ordering::Relaxed), 3, "event 1 came twice");
    assert_eq!(database.ask(EFFECTS), "1,2");
}

// Verifies: ARC-021, ARC-040.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn many_dispatchers_deliver_each_event_once_and_in_order() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    for number in 1..=12 {
        let events = [Moved(1), Moved(2), Moved(3)];
        write_events(&mut ctx, subject(number), &events)
            .await
            .unwrap();
    }
    let mut dispatchers = tokio::task::JoinSet::new();
    for _ in 0..4 {
        let kept = database.open("part_one");
        dispatchers.spawn(async move {
            let (clock, other) = (clock(), OtherModule::default());
            let results = deliver_all(&kept, &clock, "other", &other).await;
            (results, other.seen.load(Ordering::Relaxed))
        });
    }
    let mut seen = 0;
    while let Some(result) = dispatchers.join_next().await {
        let (results, count) = result.unwrap();
        assert!(results.iter().all(|one| *one == Delivery::Done(3)));
        seen += count;
    }
    assert_eq!(seen, 36);
    assert_eq!(
        database.ask("SELECT count(*), sum(amount) FROM other.items"),
        "36|72"
    );
}

// Verifies: ARC-021.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_holder_that_was_replaced_can_note_nothing() {
    let database = migrated().await;
    let kept = database.open("part_one");
    let clock = clock();
    write_events(&mut context(&kept), subject(1), &[Moved(5)])
        .await
        .unwrap();
    let other = OtherModule::default();
    other.falls_silent.store(1, Ordering::Relaxed);
    let slow = deliver_all(&kept, &clock, "other", &other);
    let taken = async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        // Another holder, as the database sees it.
        let take = "UPDATE sample.kit_deliveries SET fence = fence + 1, attempts = 2";
        database.as_module(&[take]).unwrap();
    };
    // The silent subscriber is given up after its 10 s.
    let (results, ()) = tokio::join!(slow, taken);
    assert_eq!(results, [Delivery::Lost]);
    assert_eq!(
        database.ask("SELECT passed, attempts, state FROM sample.kit_deliveries"),
        "0|2|open"
    );
}

// Verifies: ARC-021.
#[tokio::test]
async fn events_go_when_their_time_is_over_and_everybody_has_them() {
    let database = migrated().await;
    let kept = database.open("part_one");
    let (clock, other) = (clock(), OtherModule::default());
    let mut ctx = context(&kept);
    write_events(&mut ctx, subject(1), &[Moved(5), Closed])
        .await
        .unwrap();
    let old = "INSERT INTO sample.kit_outbox (kind, subject, sequence, trace, data, at)
        SELECT 'sample.moved.v1', subject, n, trace, '{}', '2020-01-01'
        FROM sample.kit_outbox CROSS JOIN generate_series(3, 4) AS n WHERE sequence = 1";
    let number = "UPDATE sample.kit_subjects SET sequence = sequence + 1";
    let wanted = "UPDATE sample.kit_deliveries SET wanted = 4 WHERE subscriber = 'other'";
    database.as_module(&[number, number, old, wanted]).unwrap();
    let subscribers: [(&str, &dyn Subscriber); 1] = [("other", &other)];
    let dispatcher =
        Dispatcher::<SampleEvent>::new(&kept, &clock, cell(1), Settings::default(), &subscribers);
    assert_eq!(dispatcher.forget_past().await, Ok(0), "not delivered yet");
    let early = database.as_module(&["DELETE FROM sample.kit_outbox WHERE at < '2021-01-01'"]);
    assert!(early.unwrap_err().contains("WC003"), "nor by hand");
    assert_eq!(dispatcher.deliver_next().await, Ok(Some(Delivery::Done(4))));
    assert_eq!(dispatcher.forget_past().await, Ok(2));
    assert_eq!(database.ask("SELECT count(*) FROM sample.kit_outbox"), "2");
    let next = write_events(&mut ctx, subject(1), &[Moved(1)]).await;
    assert_eq!(next, Ok(vec![5]), "the numbers go on");
}

// Verifies: RPT-005, ARC-021.
#[tokio::test]
async fn a_subscriber_hears_up_to_when_it_has_every_event() {
    let database = migrated().await;
    let kept = database.open("part_one");
    let (clock, other) = (clock(), OtherModule::default());
    let subscribers: [(_, &dyn Subscriber); 1] = [("other", &other)];
    let settings = Settings::new(3, Duration::from_hours(24 * 7)).unwrap();
    let dispatcher = Dispatcher::<SampleEvent>::new(&kept, &clock, cell(1), settings, &subscribers);
    let empty = dispatcher.delivered_up_to("other").await.unwrap();

    write_events(&mut context(&kept), subject(1), &[Moved(5)])
        .await
        .unwrap();
    let written: i64 = database
        .ask("SELECT floor(extract(epoch FROM max(at)) * 1000)::bigint FROM sample.kit_outbox")
        .parse()
        .unwrap();
    let waiting = dispatcher.delivered_up_to("other").await.unwrap();
    assert!(waiting >= empty);
    assert!(waiting.unix_millis() < written, "its own event is missing");

    // One that failed for good is missing just as well.
    other.refuses.store(3, Ordering::Relaxed);
    for second in [1_i64, 60, 3600] {
        set(&clock, second);
        deliver_all(&kept, &clock, "other", &other).await;
    }
    let failed = dispatcher.delivered_up_to("other").await.unwrap();
    assert!(failed.unix_millis() < written, "a failed event is missing");

    let repeat = Cause::operation("sample.Repeat");
    let again = context(&kept)
        .transaction(repeat, async |tx| repeat_all(tx, Sample, "other").await)
        .await;
    assert_eq!(again, Ok::<_, DbError>(1));
    deliver_all(&kept, &clock, "other", &other).await;
    let all = dispatcher.delivered_up_to("other").await.unwrap();
    assert!(all.unix_millis() > written, "nothing is missing any more");
}
