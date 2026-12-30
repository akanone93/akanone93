// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a receiver accepts, and from whom.

use kit_db::{Cause, Constraint, Context, DbError};
use kit_events::{Definer, Envelope, Handled, News, NotAccepted, Sender, receive};
use kit_ids::{EventId, SeededRandom};

use crate::harness::migrated;
use crate::modules::Other;
use crate::sample::{AddEffect, EFFECTS, SAMPLES, cell, clock, subject};

fn envelope(event: u64, sequence: i64) -> Envelope {
    let id = EventId::new(&clock(), &SeededRandom::new(event));
    let json = format!(
        r#"{{"specversion":"1.0","id":"{id}","type":"sample.moved.v1","source":"{}/samples",
        "subject":"{}","time":"2026-12-01T09:15:04.120Z","sequence":"{sequence}",
        "cause":"cau_{}","traceparent":"00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01",
        "data":{{"amount":5}}}}"#,
        cell(1),
        subject(1),
        id.to_string().split_at(4).1,
    );
    Envelope::read(json.as_bytes()).unwrap()
}

fn news(event: u64, sequence: i64) -> News {
    let sender = Sender::new(cell(1), &[SAMPLES]);
    sender.accept(envelope(event, sequence)).unwrap()
}

async fn handle(ctx: &mut Context, news: &News) -> Result<Handled<u64>, DbError> {
    let number = news.envelope().sequence();
    receive(ctx, Other, news, Cause::event("other.OnSample"), |tx| {
        Box::pin(async move { tx.run::<AddEffect<Other>>((number,)).await })
    })
    .await
}

// Verifies: ARC-076.
#[test]
fn an_event_is_accepted_only_from_the_part_that_defines_its_type() {
    let another = Definer {
        module: "another",
        schema: "another",
    };
    let mixed = [
        Definer {
            module: "another",
            ..SAMPLES
        },
        Definer {
            schema: "another",
            ..SAMPLES
        },
    ];
    let accept = |sender: Sender<'_>| sender.accept(envelope(1, 1)).map(|_| ());
    assert_eq!(accept(Sender::new(cell(1), &[another, SAMPLES])), Ok(()));
    let refused = Err(NotAccepted::NotItsType);
    assert_eq!(accept(Sender::new(cell(1), &[another])), refused);
    assert_eq!(accept(Sender::new(cell(1), &mixed)), refused);
    assert_eq!(accept(Sender::new(cell(1), &[])), refused);
    let foreign = Err(NotAccepted::OtherCell);
    assert_eq!(accept(Sender::new(cell(2), &[SAMPLES])), foreign);
}

// Verifies: ARC-021.
#[tokio::test]
async fn a_repeated_event_has_no_second_effect() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    assert_eq!(handle(&mut ctx, &news(1, 1)).await, Ok(Handled::Now(1)));
    assert_eq!(handle(&mut ctx, &news(1, 1)).await, Ok(Handled::Before));
    // The sender leaves out the numbers of types that this module does not want.
    assert_eq!(handle(&mut ctx, &news(4, 4)).await, Ok(Handled::Now(1)));
    assert_eq!(handle(&mut ctx, &news(1, 1)).await, Ok(Handled::Before));
    let twice = DbError::Refused {
        kind: Constraint::Unique,
        name: "kit_inbox_order".to_owned(),
    };
    assert_eq!(handle(&mut ctx, &news(5, 4)).await, Err(twice));
    assert_eq!(database.ask(EFFECTS), "1,4");
    let noted = "SELECT source, sequence FROM other.kit_inbox";
    assert_eq!(database.ask(noted), "samples|4");
}

// Verifies: ARC-021.
#[tokio::test]
async fn an_event_whose_work_fails_is_not_noted() {
    let database = migrated().await;
    let mut ctx = database.context("part_one");
    let news = news(1, 1);
    let work = receive(
        &mut ctx,
        Other,
        &news,
        Cause::event("other.OnSample"),
        |tx| {
            Box::pin(async move {
                tx.run::<AddEffect<Other>>((1,)).await?;
                Err::<(), _>(DbError::LockOrder)
            })
        },
    );
    assert_eq!(work.await, Err(DbError::LockOrder));
    assert_eq!(database.ask("SELECT count(*) FROM other.kit_inbox"), "0");
    assert_eq!(handle(&mut ctx, &news).await, Ok(Handled::Now(1)));
}
