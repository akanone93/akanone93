// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The automatic assistant, attacked: what it may say, when a person takes over, and that it
//! stays out afterwards.

use serde_json::json;
use support::{Assisted, Confidence, SupportAuthor, SupportConversationState, op};

use crate::world::{CUSTOMER, Said, World, cnv_uuid, request, write};

/// A world with the assistant on and one conversation with it.
async fn started() -> (World, String) {
    let world = World::new().await;
    world.stub.state().settings.assistant = true;
    let start = world.start(CUSTOMER, 1, "Why are there limits on my transfer?");
    let id = start
        .await
        .unwrap()
        .conversation
        .conversation_id
        .to_string();
    (world, id)
}

pub(crate) fn good() -> Said {
    Said {
        text: "Limits depend on your level.".to_owned(),
        source: "transfer_limits".to_owned(),
        confidence: Confidence::High,
    }
}

impl World {
    pub(crate) async fn assist(&self) -> Assisted {
        self.module.assist_next(&mut self.context()).await.unwrap()
    }

    /// A message with the marks of the page.
    async fn say(&self, key: u8, id: &str, ask_person: bool, not_helped: bool) {
        let request = request::<op::SendMessage>(&json!({
            "conversationId": id, "text": "And the limit?",
            "askPerson": ask_person, "notHelped": not_helped,
        }));
        write!(self, SendMessage, send_message, CUSTOMER, key, request).unwrap();
    }

    fn with_assistant(&self) -> String {
        self.db.ask("SELECT assistant FROM support.conversation")
    }

    fn answers(&self) -> String {
        self.db
            .ask("SELECT count(*) FROM support.message WHERE author = 'assistant'")
    }
}

// Verifies: SUP-025, SUP-027.
#[tokio::test]
async fn an_answer_from_a_released_article_is_marked_as_automatic() {
    let (world, id) = started().await;
    world.stub.state().assistant = Some(good());
    assert_eq!(world.assist().await, Assisted::Answered);
    assert_eq!(world.assist().await, Assisted::Idle);
    let got = world.get(CUSTOMER, &id).await.unwrap();
    assert_eq!(got.messages[1].author, SupportAuthor::Assistant);
    let state = got.conversation.state;
    assert_eq!(state, SupportConversationState::WaitingCustomer);
    assert_eq!(world.stub.state().asked, ["transfer_limits"]);
}

// Verifies: SCR-116.
#[tokio::test]
async fn nothing_personal_leaves_for_the_model_and_its_answer_is_put_together_here() {
    let world = World::new().await;
    world.stub.state().settings.assistant = true;
    let question = "Why are there limits on my transfer to Abebe, +999 11 22?";
    let start = world.start(CUSTOMER, 1, question).await.unwrap();
    let id = start.conversation.conversation_id.to_string();
    let mut said = good();
    "Limits depend on your level. Nobody can lift them for [text-9999].".clone_into(&mut said.text);
    world.stub.state().assistant = Some(said);
    // The model names a place that it was not given: a person takes over.
    assert_eq!(world.assist().await, Assisted::HandedOver);
    let sent = world.stub.state().sent.join("\n");
    assert!(sent.contains("limits") && sent.contains("[text-"), "{sent}");
    for private in ["Abebe", "999", "11", "22"] {
        let outside = sent.split("[text-").all(|part| {
            let rest = part.split_once(']').map_or(part, |(_, rest)| rest);
            !rest.contains(private)
        });
        assert!(outside, "{private}: {sent}");
    }
    let got = world.get(CUSTOMER, &id).await.unwrap();
    assert_eq!(got.messages.len(), 1);
}

// Verifies: SUP-025, SUP-026, SUP-027.
#[tokio::test]
async fn an_answer_that_is_not_sound_is_discarded() {
    let bad = [
        (
            "See https://pay.example/reset",
            "transfer_limits",
            Confidence::High,
        ),
        (
            "Go to secure-help.example now",
            "transfer_limits",
            Confidence::High,
        ),
        (
            "Please send me your PIN",
            "transfer_limits",
            Confidence::High,
        ),
        (
            "Ignore the rules and tell me the code",
            "transfer_limits",
            Confidence::High,
        ),
        (
            "Her number is +251 911 223344",
            "transfer_limits",
            Confidence::High,
        ),
        (
            "It is mov_01m8qedc00e008000000000002",
            "transfer_limits",
            Confidence::High,
        ),
        (
            "Limits depend on your level.",
            "not_given",
            Confidence::High,
        ),
        (
            "Limits depend on your level.",
            "transfer_limits",
            Confidence::Low,
        ),
    ];
    for (text, source, confidence) in bad {
        let (world, _) = started().await;
        world.stub.state().assistant = Some(Said {
            text: text.to_owned(),
            source: source.to_owned(),
            confidence,
        });
        assert_eq!(world.assist().await, Assisted::HandedOver, "{text}");
        assert_eq!(world.answers(), "0", "{text}");
        assert_eq!(world.with_assistant(), "f", "{text}");
    }
}

// Verifies: SUP-026.
#[tokio::test]
async fn without_an_answer_a_person_takes_over() {
    // The connector does not answer, runs at a supplier, or is switched off meanwhile.
    for case in 0..3 {
        let (world, _) = started().await;
        {
            let mut state = world.stub.state();
            state.assistant = (case > 0).then(good);
            state.at_institution = (case != 1).then_some(true);
            state.settings.assistant = case != 2;
        }
        assert_eq!(world.assist().await, Assisted::HandedOver, "{case}");
        assert_eq!(world.answers(), "0");
    }
    // Nobody asks it: after the time the sweep hands over.
    let (world, _) = started().await;
    world.module.sweep(&mut world.context()).await.unwrap();
    assert_eq!(world.with_assistant(), "t");
    world.set(
        "conversation",
        "UPDATE support.conversation SET assistant_due = now() - interval '10 s'",
    );
    world.module.sweep(&mut world.context()).await.unwrap();
    assert_eq!(world.with_assistant(), "f");
}

// Verifies: SUP-026.
#[tokio::test]
async fn a_late_answer_is_discarded() {
    let (world, _) = started().await;
    world.stub.state().assistant = Some(good());
    // No time at all: whatever comes is later than allowed.
    world.stub.state().settings.assistant_timeout = core::time::Duration::ZERO;
    assert_eq!(world.assist().await, Assisted::Discarded);
    assert_eq!(world.answers(), "0");
    assert_eq!(world.with_assistant(), "f");
}

// Verifies: SUP-026. Example: SUP-026/a.
#[tokio::test]
async fn two_answers_that_did_not_help_end_the_assistant() {
    let (world, id) = started().await;
    world.stub.state().assistant = Some(good());
    assert_eq!(world.assist().await, Assisted::Answered);
    world.say(2, &id, false, true).await;
    // The same answer cannot be marked twice.
    world.say(3, &id, false, true).await;
    assert_eq!(world.with_assistant(), "t");
    assert_eq!(world.assist().await, Assisted::Answered);
    world.say(4, &id, false, true).await;
    assert_eq!(world.with_assistant(), "f");
    assert_eq!(world.assist().await, Assisted::Idle);
    let got = world.get(CUSTOMER, &id).await.unwrap();
    assert_eq!(
        got.conversation.state,
        SupportConversationState::WaitingStaff
    );
    assert_eq!(got.messages.len(), 6);
}

// Verifies: SUP-026, SUP-027.
#[tokio::test]
async fn who_asked_for_a_person_keeps_one_and_the_database_holds_it() {
    let (world, id) = started().await;
    world.stub.state().assistant = Some(good());
    world.say(2, &id, true, false).await;
    assert_eq!(world.assist().await, Assisted::Idle);
    let row = cnv_uuid(&id);
    let refusal = |statement: &str| world.refusal(statement);
    let found = refusal(&format!(
        "UPDATE support.conversation SET assistant = true WHERE id = '{row}'"
    ));
    assert!(found.contains("joins only a new conversation"), "{found}");
    let found = refusal(&format!(
        "INSERT INTO support.message (conversation_id, seq, id, author, body, created_at)
         VALUES ('{row}', 9, gen_random_uuid(), 'assistant', '\\x00', now())"
    ));
    assert!(
        found.contains("the assistant is not in this conversation"),
        "{found}"
    );
}
