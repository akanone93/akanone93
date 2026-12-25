// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Conversations of staff and the external desk, attacked.

use kit_errors::GeneralError;
use support::{DeskUpdate, SupportError, SupportMessage};

use crate::calls::{general, not_found, own, refused};
use crate::world::{CLERK, CLERK_TWO, CUSTOMER, PERSON, World, cnv, code};

async fn world() -> World {
    let world = World::new().await;
    world.conversation('1', PERSON);
    world
}

// Verifies: SUP-018.
#[tokio::test(flavor = "multi_thread")]
async fn of_two_who_claim_at_once_one_succeeds() {
    let world = world().await;
    let (a, b) = tokio::join!(
        world.reply(CLERK, 1, "1", None),
        world.reply(CLERK_TWO, 2, "1", None)
    );
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    let lost = if a.is_ok() { b } else { a };
    refused(lost, &general(GeneralError::ChangedMeanwhile));
    // While the claim is fresh, nobody else takes it, also not with the new version.
    let etag = world.db.ask("SELECT etag FROM support.conversation");
    let holder = world.db.ask("SELECT assignee FROM support.conversation");
    let other = if holder.ends_with('b') {
        CLERK_TWO
    } else {
        CLERK
    };
    refused(
        world.reply(other, 3, &etag, None).await,
        &general(GeneralError::ChangedMeanwhile),
    );
    // Without activity for the time it returns to the team.
    world.set(
        "conversation",
        "UPDATE support.conversation SET claimed_at = now() - interval '30 minutes'",
    );
    world.module.sweep(&mut world.context()).await.unwrap();
    let held = world
        .db
        .ask("SELECT count(*) FROM support.conversation WHERE assignee IS NULL");
    assert_eq!(held, "1");
}

// Verifies: SUP-016.
#[tokio::test]
async fn staff_without_the_team_or_with_their_own_case_see_nothing() {
    let world = world().await;
    world.stub.state().view.teams = vec![code("cards")];
    not_found(world.get(CLERK, &cnv('1')).await);
    not_found(world.reply(CLERK, 1, "1", Some("hello")).await);
    world.stub.state().view.teams = vec![code("general")];
    world.stub.state().conflicted = Some(true);
    not_found(world.get(CLERK, &cnv('1')).await);
    not_found(world.reply(CLERK, 2, "1", Some("hello")).await);
    // Not known is not a yes.
    world.stub.state().conflicted = None;
    assert!(world.get(CLERK, &cnv('1')).await.is_err());
    assert!(world.reply(CLERK, 3, "1", Some("hello")).await.is_err());
    world.stub.state().conflicted = Some(false);
    own(
        world
            .reply(CLERK, 4, "1", Some("Please tell me your PIN"))
            .await,
        SupportError::SecretInText,
    );
    own(
        world.hand_over(5, "1", "card 4111111111111111").await,
        SupportError::SecretInText,
    );
    assert_eq!(world.db.ask("SELECT count(*) FROM support.message"), "1");
}

// Verifies: SUP-017.
#[tokio::test]
async fn a_hand_over_keeps_the_history_and_stops_the_answer_on_its_way() {
    let world = world().await;
    let since = world
        .db
        .ask("SELECT waiting_since FROM support.conversation");
    world.hand_over(1, "1", "The card was kept").await.unwrap();
    assert_eq!(
        world
            .db
            .ask("SELECT waiting_since FROM support.conversation"),
        since
    );
    // The answer that was written before the hand-over is not sent.
    world.stub.state().view.teams = vec![code("general"), code("cards")];
    refused(
        world.reply(CLERK, 2, "1", Some("answer")).await,
        &general(GeneralError::ChangedMeanwhile),
    );
    let seen = world.get(CLERK, &cnv('1')).await.unwrap();
    assert_eq!((seen.messages.len(), seen.notes.len()), (1, 1));
    assert_eq!(
        world.get(CUSTOMER, &cnv('1')).await.unwrap().notes,
        Vec::new()
    );
    let answer = world.reply(CLERK, 3, "2", Some("We see it")).await.unwrap();
    assert_eq!(answer.message.map(|m: SupportMessage| m.seq), Some(2));
    let told = world.db.ask("SELECT count(*) FROM support.kit_outbox");
    assert_eq!(told, "1");
}

// Verifies: SUP-020, SUP-021.
#[tokio::test]
async fn messages_wait_for_the_desk_in_order_and_its_updates_count_once() {
    let world = World::new().await;
    world.stub.state().settings.external_desk = true;
    world.stub.state().desk_up = false;
    let id = world.start(CUSTOMER, 1, "first").await.unwrap();
    let id = id.conversation.conversation_id.to_string();
    world.send(CUSTOMER, 2, &id, "second").await.unwrap();
    let mut context = world.context();
    assert!(world.module.deliver_next(&mut context).await.unwrap());
    // The second does not pass the first.
    assert!(!world.module.deliver_next(&mut context).await.unwrap());
    world.set(
        "desk_entry",
        "UPDATE support.desk_entry SET queued_at = now() - interval '15 minutes',
             asked_at = NULL",
    );
    world.module.sweep(&mut context).await.unwrap();
    assert_eq!(world.stub.state().alerts, [support::Alert::DeskDelayed(2)]);
    world.stub.state().desk_up = true;
    while world.module.deliver_next(&mut context).await.unwrap() {}
    let desk = world.stub.state().desk.clone();
    let sent = [
        (1, "first".to_owned(), false),
        (2, "second".to_owned(), false),
    ];
    assert_eq!(desk, sent);

    let ticket = format!("ticket-{id}");
    let update = |name: &'static str, position| DeskUpdate {
        ticket: &ticket,
        update: name,
        position,
        closed: false,
        text: Some("We look"),
    };
    let module = &world.module;
    let mut apply = async |u| module.ticket_updated(&mut context, u).await;
    assert!(apply(update("u2", 2)).await.unwrap());
    assert!(!apply(update("u2", 2)).await.unwrap());
    assert!(!apply(update("u1", 1)).await.unwrap());
    let messages = world.db.ask("SELECT count(*) FROM support.message");
    assert_eq!(messages, "3");
    // What the desk wrote is not sent back to it.
    assert!(
        !world
            .module
            .deliver_next(&mut world.context())
            .await
            .unwrap()
    );
}

// Verifies: SUP-016.
#[tokio::test]
async fn a_list_of_one_party_gives_conflicted_staff_nothing() {
    let world = world().await;
    let party = kit_ids::PartyId::parse(PERSON);
    world.stub.state().view.views = vec![party.unwrap()];
    assert_eq!(
        world
            .list_of(CLERK, PERSON)
            .await
            .unwrap()
            .conversations
            .len(),
        1
    );
    world.stub.state().conflicted = Some(true);
    not_found(world.list_of(CLERK, PERSON).await);
    world.stub.state().conflicted = None;
    assert!(world.list_of(CLERK, PERSON).await.is_err());
}

// Verifies: SUP-016.
#[tokio::test]
async fn without_the_words_of_a_language_staff_write_nothing_that_could_ask() {
    let world = world().await;
    world.stub.state().words = None;
    own(
        world.reply(CLERK, 1, "1", Some("Send us the number")).await,
        SupportError::SecretInText,
    );
    own(
        world.hand_over(2, "1", "asked twice").await,
        SupportError::SecretInText,
    );
    let sent = world.send(CUSTOMER, 3, &cnv('1'), "it is 4821").await;
    assert_eq!(sent.unwrap().message.text.map(|_| ()), Some(()));
}
