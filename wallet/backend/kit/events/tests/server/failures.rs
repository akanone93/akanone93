// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Deliveries that do not succeed.

use std::sync::atomic::Ordering;

use kit_db::{Cause, Database, DbError, Reason, Tx};
use kit_events::{After, Delivery, FailedDelivery, failed, repeat, repeat_all};

use crate::harness::{context, migrated};
use crate::modules::Sample;
use crate::sample::SampleEvent::{Closed, Moved};
use crate::sample::{EFFECTS, OtherModule, clock, deliver_all, set, subject, write_events};

const REPEAT: Cause = Cause::operation("sample.RepeatEvents");
const NOT_NOW: Reason = Reason::new("not_now");

async fn list(kept: &Database, after: &After) -> Vec<FailedDelivery> {
    let page = context(kept)
        .read(async |rx| failed(rx, Sample, after).await)
        .await;
    Result::<_, DbError>::unwrap(page)
}

// Verifies: ARC-021, ARC-074.
#[tokio::test]
async fn after_the_last_attempt_the_event_stands_in_the_list_and_later_ones_wait() {
    let database = migrated().await;
    let kept = database.open("part_one");
    let (clock, other) = (clock(), OtherModule::default());
    other.refuses.store(3, Ordering::Relaxed);
    let mut ctx = context(&kept);
    write_events(&mut ctx, subject(1), &[Moved(5), Moved(6)])
        .await
        .unwrap();
    let again = [Delivery::Again { reason: NOT_NOW }];
    assert_eq!(deliver_all(&kept, &clock, "other", &other).await, again);
    assert_eq!(deliver_all(&kept, &clock, "other", &other).await, []);
    set(&clock, 1);
    assert_eq!(deliver_all(&kept, &clock, "other", &other).await, again);
    set(&clock, 2);
    assert_eq!(deliver_all(&kept, &clock, "other", &other).await, []);
    set(&clock, 3);
    let last = Delivery::Failed {
        subscriber: "other".to_owned(),
        kind: "sample.moved.v1".to_owned(),
        reason: NOT_NOW,
    };
    assert_eq!(deliver_all(&kept, &clock, "other", &other).await, [last]);

    // Another subject goes on, and a new event of this one waits.
    write_events(&mut ctx, subject(1), &[Closed]).await.unwrap();
    write_events(&mut ctx, subject(2), &[Moved(1)])
        .await
        .unwrap();
    set(&clock, 100_000);
    let results = deliver_all(&kept, &clock, "other", &other).await;
    assert_eq!(results, [Delivery::Done(1)]);

    let found = list(&kept, &After::default()).await;
    let [entry] = found.as_slice() else {
        panic!("one entry expected: {found:?}");
    };
    assert_eq!(entry.subject, subject(1).to_string());
    assert_eq!((entry.attempts, entry.waiting), (3, 3));
    assert_eq!(entry.reason, "not_now");
    assert_eq!(list(&kept, &After::entry(entry)).await, []);

    let once = ctx.transaction(REPEAT, async |tx: &mut Tx<'_>| {
        let unknown = repeat(tx, Sample, "other", &subject(2).to_string()).await?;
        assert!(!unknown, "it stands not in the list");
        repeat(tx, Sample, "other", &subject(1).to_string()).await
    });
    assert_eq!(once.await, Ok(true));
    let results = deliver_all(&kept, &clock, "other", &other).await;
    assert_eq!(results, [Delivery::Done(3)]);
    assert_eq!(database.ask(EFFECTS), "1,1,2,3");
    assert_eq!(list(&kept, &After::default()).await, []);
}

// Verifies: ARC-074.
#[tokio::test]
async fn all_failed_deliveries_of_a_subscriber_can_be_repeated_at_once() {
    let database = migrated().await;
    let kept = database.open("part_one");
    let (clock, other) = (clock(), OtherModule::default());
    other.refuses.store(9, Ordering::Relaxed);
    let mut ctx = context(&kept);
    for number in 1..=3 {
        write_events(&mut ctx, subject(number), &[Moved(5)])
            .await
            .unwrap();
    }
    for seconds in [0, 10, 20] {
        set(&clock, seconds);
        deliver_all(&kept, &clock, "other", &other).await;
    }
    assert_eq!(list(&kept, &After::default()).await.len(), 3);
    let none = ctx.transaction(REPEAT, async |tx| repeat_all(tx, Sample, "stream").await);
    assert_eq!(none.await, Ok::<_, DbError>(0));
    let all = ctx.transaction(REPEAT, async |tx| repeat_all(tx, Sample, "other").await);
    assert_eq!(all.await, Ok::<_, DbError>(3));
    let results = deliver_all(&kept, &clock, "other", &other).await;
    assert_eq!(results, [const { Delivery::Done(1) }; 3]);
    assert_eq!(database.ask(EFFECTS), "1,1,1");
}

// Verifies: ARC-021, ARC-074.
#[tokio::test]
async fn an_event_that_ends_every_program_is_given_up_too() {
    let database = migrated().await;
    let kept = database.open("part_one");
    let (clock, other) = (clock(), OtherModule::default());
    write_events(&mut context(&kept), subject(1), &[Moved(5)])
        .await
        .unwrap();
    // Three holders have taken it and ended without a word.
    let taken = "UPDATE sample.kit_deliveries SET attempts = 3, fence = 3";
    database.as_module(&[taken]).unwrap();
    let results = deliver_all(&kept, &clock, "other", &other).await;
    let given_up = Delivery::Failed {
        subscriber: "other".to_owned(),
        kind: "sample.moved.v1".to_owned(),
        reason: Reason::new("no_answer"),
    };
    assert_eq!(results, [given_up]);
    assert_eq!(other.seen.load(Ordering::Relaxed), 0);
}
