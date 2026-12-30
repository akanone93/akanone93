// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Help articles, writing and files, attacked.

use kit_contract::Caller;
use kit_errors::GeneralError;
use serde_json::{Value, json};
use support::{Finding, SupportApi, SupportError, SupportMediaType, SupportScan, op};

use crate::calls::{PHOTO, general, not_found, own, refused};
use crate::world::{CUSTOMER, PERSON, STRANGER, Verdicts, World, admit, cnv, request, write};

async fn search(world: &World, who: Caller, query: Option<&str>) -> Vec<String> {
    let mut body = json!({ "language": "en" });
    if let Some(query) = query {
        body["query"] = Value::from(query);
    }
    let admitted = admit::<op::SearchHelp>((who, false), 1);
    let mut context = world.context();
    let request = request::<op::SearchHelp>(&body);
    let answer = world
        .module
        .search_help(&mut context, &admitted, request)
        .await
        .unwrap();
    answer
        .articles
        .iter()
        .map(|a| a.code.as_str().to_owned())
        .collect()
}

// Verifies: SUP-003, SUP-004, SUP-005.
// Example: SUP-003/a.
#[tokio::test]
async fn articles_are_found_with_mistakes_and_misses_are_counted() {
    let world = World::new().await;
    let found = search(&world, Caller::Public, Some("tranfser limts")).await;
    assert_eq!(found, ["transfer_limits"]);
    assert_eq!(
        search(&world, Caller::Public, None).await,
        ["transfer_limits"]
    );
    // A public operation learns nothing of who asks: other articles never leave it.
    assert_eq!(
        search(&world, Caller::Public, Some("float")).await,
        Vec::<String>::new()
    );
    assert_eq!(
        search(&world, Caller::Customer, Some("float")).await,
        Vec::<String>::new()
    );
    for _ in 0..2 {
        let query = "zebra 0911223344 me@x.example";
        assert_eq!(
            search(&world, Caller::Public, Some(query)).await,
            Vec::<String>::new()
        );
    }
    let misses = world.db.ask(
        "SELECT string_agg(query || ':' || count, ',' ORDER BY query) FROM support.search_miss",
    );
    assert_eq!(misses.trim(), "float:2,zebra:2");
}

// Verifies: SUP-006.
#[tokio::test]
async fn a_second_rating_replaces_the_first() {
    let world = World::new().await;
    for (key, helped) in [(1, true), (2, false)] {
        let rate = request::<op::RateArticle>(&json!({
            "code": "transfer_limits", "version": 1, "language": "en", "helped": helped,
        }));
        write!(world, RateArticle, rate_article, CUSTOMER, key, rate).unwrap();
    }
    let kept = world
        .db
        .ask("SELECT string_agg(helped::text, ',') FROM support.article_feedback");
    assert_eq!(kept.trim(), "false");
}

// Verifies: SUP-010, SUP-011, SUP-013.
#[tokio::test]
async fn a_start_attaches_only_what_was_ticked_and_stops_at_the_limit() {
    let world = World::new().await;
    let page = json!({ "page": "home", "movementId": "mov_01m8qedc00e008000000000001" });
    for (key, ticked) in [(1, false), (2, true)] {
        let body = json!({
            "language": "en", "channel": "SUPPORT_CHANNEL_APP", "text": "Help",
            "context": page, "attachContext": ticked,
        });
        let start = request::<op::StartConversation>(&body);
        let answer = write!(
            world,
            StartConversation,
            start_conversation, CUSTOMER, key, start
        )
        .unwrap();
        assert_eq!(answer.conversation.context.is_some(), ticked);
        assert!(answer.hours.open_now);
    }
    world.start(CUSTOMER, 3, "three").await.unwrap();
    own(
        world.start(CUSTOMER, 4, "four").await,
        SupportError::TooManyConversations,
    );
    // Two at the same moment do not pass the limit either.
    let (a, b) = tokio::join!(world.start(STRANGER, 5, "a"), world.start(STRANGER, 6, "b"));
    assert!(a.is_ok() && b.is_ok());
    world.stub.state().settings.open_conversations = 3;
    let (a, b) = tokio::join!(world.start(STRANGER, 7, "c"), world.start(STRANGER, 8, "d"));
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
}

// Verifies: SUP-012.
// Example: SUP-012/a.
#[tokio::test(flavor = "multi_thread")]
async fn the_same_message_sent_again_is_stored_once() {
    let world = World::new().await;
    world.conversation('1', PERSON);
    let one = cnv('1');
    let (a, b) = tokio::join!(
        world.send(CUSTOMER, 1, &one, "Where is it?"),
        world.send(CUSTOMER, 1, &one, "Where is it?")
    );
    assert_eq!(a.unwrap(), b.unwrap());
    let third = world.send(CUSTOMER, 1, &cnv('1'), "Where is it?").await;
    assert_eq!(third.unwrap().message.seq, 2);
    refused(
        world.send(CUSTOMER, 1, &cnv('1'), "Other words").await,
        &general(GeneralError::KeyReused),
    );
    let next = world.send(CUSTOMER, 2, &cnv('1'), "Hello?").await.unwrap();
    assert_eq!(next.message.seq, 3);
}

// Verifies: SUP-012.
#[tokio::test]
async fn nobody_reaches_the_conversation_of_another() {
    let world = World::new().await;
    world.conversation('1', PERSON);
    not_found(world.get(STRANGER, &cnv('1')).await);
    not_found(world.send(STRANGER, 1, &cnv('1'), "mine now").await);
    not_found(world.solve(STRANGER, 2, &cnv('1')).await);
    not_found(world.get(STRANGER, &cnv('9')).await);
    assert_eq!(
        world.get(CUSTOMER, &cnv('1')).await.unwrap().messages.len(),
        1
    );
}

// Verifies: SUP-012, SUP-016.
#[tokio::test]
async fn a_closed_conversation_takes_no_message_and_secrets_are_not_stored() {
    let world = World::new().await;
    world.conversation('1', PERSON);
    let said = world.send(CUSTOMER, 1, &cnv('1'), "my PIN is 4821").await;
    let shown = format!("{:?}", world.get(CUSTOMER, &cnv('1')).await.unwrap());
    assert!(
        !shown.contains("4821") && !shown.contains("payment"),
        "{shown}"
    );
    let text = said.unwrap().message.text.unwrap();
    assert_eq!(
        kit_contract::Wire::write(&text),
        Value::from("my PIN is ****")
    );
    let stored = world
        .db
        .ask("SELECT count(*) FROM support.message WHERE position('PIN'::bytea in body) > 0");
    assert_eq!(stored, "0");

    world.solve(CUSTOMER, 2, &cnv('1')).await.unwrap();
    // Within the time the customer writes again and it waits for staff.
    world
        .send(CUSTOMER, 3, &cnv('1'), "one more")
        .await
        .unwrap();
    world.solve(CUSTOMER, 4, &cnv('1')).await.unwrap();
    world.set(
        "conversation",
        "UPDATE support.conversation SET solved_at = now() - interval '73 hours'",
    );
    let late = world.send(CUSTOMER, 5, &cnv('1'), "too late").await;
    refused(
        late,
        &general(GeneralError::InvalidRequest {
            field: "conversation_id",
        }),
    );
    world.module.sweep(&mut world.context()).await.unwrap();
    let closed = world.send(CUSTOMER, 6, &cnv('1'), "too late").await;
    refused(
        closed,
        &general(GeneralError::InvalidRequest {
            field: "conversation_id",
        }),
    );
    let state = world.db.ask("SELECT state FROM support.conversation");
    assert_eq!(state, "closed");
}

// Verifies: SUP-014.
#[tokio::test]
async fn a_file_is_taken_only_as_what_its_content_shows() {
    let world = World::new().await;
    world.conversation('1', PERSON);
    let text = b"#!/bin/sh\nrm -rf";
    let jpeg = Some(("file", "image/jpeg", &text[..]));
    own(
        world.part(1, 0, text, jpeg).await,
        SupportError::FileNotAccepted,
    );
    let png = Some(("file", "image/png", &PHOTO[..]));
    own(
        world.part(2, 0, &PHOTO, png).await,
        SupportError::FileNotAccepted,
    );
    let voice = Some(("voice", "image/jpeg", &PHOTO[..]));
    own(
        world.part(3, 0, &PHOTO, voice).await,
        SupportError::FileNotAccepted,
    );
    // Other bytes than the named hash, and more bytes than the named size.
    let mut other = PHOTO;
    other[7] = 9;
    let head = Some(("file", "image/jpeg", &PHOTO[..]));
    own(
        world.part(4, 0, &other, head).await,
        SupportError::FileNotAccepted,
    );
    let longer = [&PHOTO[..], &PHOTO[..]].concat();
    own(
        world.part(5, 0, &longer, head).await,
        SupportError::FileNotAccepted,
    );
    world.stub.state().settings.file_max_bytes = 7;
    own(world.photo(6).await, SupportError::FileNotAccepted);
    world.stub.state().settings.file_max_bytes = 10 << 20;
    assert_eq!(world.db.ask("SELECT count(*) FROM support.part"), "0");

    // Parts in any order; it takes effect with the last one.
    let tail = world.part(7, 1, &PHOTO[4..], None).await.unwrap();
    assert!(!tail.complete);
    let whole = Some(("file", "image/jpeg", &PHOTO[..]));
    let done = world.part(7, 0, &PHOTO[..4], whole).await.unwrap();
    let file = done.attachment.unwrap();
    assert_eq!(
        (file.media_type, file.scan),
        (SupportMediaType::Jpeg, SupportScan::Checking)
    );
    world.stub.state().settings.files_per_case = 1;
    own(world.photo(8).await, SupportError::FileNotAccepted);
}

/// An Ogg Opus stream of this many packets of 60 ms.
fn voice(packets: usize) -> Vec<u8> {
    fn page(segments: &[&[u8]]) -> Vec<u8> {
        let mut page = b"OggS".to_vec();
        page.resize(26, 0);
        page.push(segments.len() as u8);
        page.extend(segments.iter().map(|s| s.len() as u8));
        for segment in segments {
            page.extend_from_slice(segment);
        }
        page
    }
    let mut all = page(&[b"OpusHead0123456789A"]);
    all.extend(page(&[b"OpusTags"]));
    let packet: &[u8] = &[0x18, 0];
    for chunk in vec![packet; packets].chunks(200) {
        all.extend(page(chunk));
    }
    all
}

// Verifies: SUP-014.
#[tokio::test]
async fn a_voice_message_is_measured_by_its_packets() {
    let world = World::new().await;
    world.conversation('1', PERSON);
    let long = voice(2001);
    let head = Some(("voice", "audio/ogg", &long[..]));
    own(
        world.part(1, 0, &long, head).await,
        SupportError::FileNotAccepted,
    );
    let short = voice(2000);
    let head = Some(("voice", "audio/ogg", &short[..]));
    assert!(world.part(2, 0, &short, head).await.unwrap().complete);
}

fn scan_of(world: &World) -> String {
    world
        .db
        .ask("SELECT string_agg(scan, ',') FROM support.attachment")
}

fn due_again(world: &World) {
    world.set(
        "attachment",
        "UPDATE support.attachment SET asked_at = NULL",
    );
}

// Verifies: SUP-015.
// Example: SUP-015/a.
#[tokio::test]
async fn a_file_waits_until_the_scanner_has_spoken() {
    let world = World::new().await;
    world.conversation('1', PERSON);
    world.photo(1).await.unwrap();
    let mut context = world.context();
    // Nothing answers.
    assert!(world.module.scan_next(&mut context).await.unwrap());
    world.module.sweep(&mut context).await.unwrap();
    assert_eq!(scan_of(&world), "checking");
    assert_eq!(world.stub.state().alerts, Vec::<support::Alert>::new());
    world.set(
        "attachment",
        "UPDATE support.attachment SET completed_at = now() - interval '5 minutes'",
    );
    world.module.sweep(&mut context).await.unwrap();
    world.module.sweep(&mut context).await.unwrap();
    assert_eq!(world.stub.state().alerts, [support::Alert::ScanOverdue(1)]);
    // A verdict for other bytes releases nothing.
    due_again(&world);
    world.stub.state().scan = Some(Verdicts(None));
    world.stub.state().wrong_hash = true;
    world.module.scan_next(&mut context).await.unwrap();
    assert_eq!(scan_of(&world), "checking");
    due_again(&world);
    world.stub.state().wrong_hash = false;
    world.module.scan_next(&mut context).await.unwrap();
    assert_eq!(scan_of(&world), "clean");
    assert!(!world.module.scan_next(&mut context).await.unwrap());
}

// Verifies: SUP-015.
#[tokio::test]
async fn a_rejected_file_is_deleted_and_the_sender_told() {
    let world = World::new().await;
    world.conversation('1', PERSON);
    world.photo(1).await.unwrap();
    world.stub.state().scan = Some(Verdicts(Some(Finding::Infected)));
    let mut context = world.context();
    world.module.scan_next(&mut context).await.unwrap();
    assert_eq!(scan_of(&world), "rejected");
    assert_eq!(world.db.ask("SELECT count(*) FROM support.part"), "0");
    world.module.sweep(&mut context).await.unwrap();
    world.module.sweep(&mut context).await.unwrap();
    assert_eq!(world.stub.state().told, [Finding::Infected]);
    own(
        world.part(1, 1, &PHOTO, None).await,
        SupportError::FileUnsafe,
    );
}

// Verifies: SUP-002.
#[tokio::test]
async fn a_shown_error_code_is_answered_with_its_article_or_the_search() {
    let world = World::new().await;
    let ask = |code: &str| json!({"language": "en", "errorCode": code});
    let mut context = world.context();
    for (code, expected) in [("WLT-1001", vec!["transfer_limits"]), ("WLT-9999", vec![])] {
        let body = ask(code);
        let admitted = admit::<op::SearchHelp>((Caller::Customer, false), 1);
        let answer = world
            .module
            .search_help(&mut context, &admitted, request::<op::SearchHelp>(&body))
            .await
            .unwrap();
        let found: Vec<&str> = answer.articles.iter().map(|a| a.code.as_str()).collect();
        if expected.is_empty() {
            // No article links it: the search of the page, here the kept articles.
            assert_eq!(found, ["transfer_limits"]);
        } else {
            assert!(found.contains(&"transfer_limits"), "{found:?}");
            assert!(!found.contains(&"float"), "not public: {found:?}");
        }
    }
}
