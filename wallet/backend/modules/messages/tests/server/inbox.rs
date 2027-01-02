// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The inbox, documents and secure letters, and attacks on them.

use kit_contract::PersonalParts as _;
use kit_contract::testing::Ask;
use kit_contract::{
    Admitted, Caller, Code, Declared, PersonalData as _, PersonalText, Token, UuidText,
};
use kit_ids::{MessageId, PartyId};
use messages::{
    ConfirmReadRequest, GetDocumentRequest, GetMessageRequest, GetStatusRequest, ListInboxRequest,
    ListInboxResponse, MarkReadRequest, MessageApi, MessageState, MessageTopic, SendRequest, op,
};

use crate::intake::{happening, text};
use crate::prefs::Refused;
use crate::world::{World, rule};

fn call<O: Declared>(another: bool) -> Admitted<O> {
    let ask = Ask::new(O::OPERATION, Caller::Customer).unwrap();
    let ask = if another { ask.another() } else { ask };
    Admitted::check(&ask.call().unwrap()).unwrap()
}

async fn person(world: &World, another: bool) -> PartyId {
    let admitted = call::<op::ListInbox>(another);
    world.register(admitted.principal().party().unwrap()).await
}

async fn list(world: &World, another: bool, search: Option<&str>) -> ListInboxResponse {
    let request = ListInboxRequest {
        category: None,
        search: search.map(|s| PersonalText::new(s.into())),
        page_size: Some(2),
        page_token: None,
    };
    let mut context = world.context();
    let admitted = call(another);
    let module = &world.module;
    module
        .list_inbox(&mut context, &admitted, request)
        .await
        .unwrap()
}

async fn mark(world: &World, another: bool, ids: Vec<MessageId>) -> Result<u64, String> {
    let admitted = call::<op::MarkRead>(another);
    let (module, admitted) = (&world.module, &admitted);
    let mut context = world.context();
    let cause = kit_db::Cause::operation("message.MarkRead");
    let done = context
        .transaction_boxed(cause, |tx| {
            let message_ids = ids.clone();
            Box::pin(async move {
                let request = MarkReadRequest { message_ids };
                module
                    .mark_read(tx, admitted, request)
                    .await
                    .map_err(Refused)
            })
        })
        .await;
    done.map(|done| done.unread_count)
        .map_err(|Refused(refused)| format!("{refused:?}"))
}

// Verifies: MSG-050.
#[tokio::test]
async fn the_inbox_is_only_that_of_its_own_person() {
    let world = World::new().await;
    world
        .book
        .add("news", rule("news", MessageTopic::Service, &[]));
    let (me, other) = (person(&world, false).await, person(&world, true).await);
    let mut context = world.context();
    let mut made = Vec::new();
    for (id, party, note) in [
        ("evt_1", me, "apples"),
        ("evt_2", me, "pears"),
        ("evt_3", me, "plums"),
        ("evt_4", other, "secret"),
    ] {
        let mut event = happening(id, party, note);
        event.event = "news".into();
        made.extend(world.module.take_event(&mut context, &event).await.unwrap());
    }
    let first = list(&world, false, None).await;
    assert_eq!((first.messages.len(), first.unread_count), (2, 3));
    assert!(first.next_page_token.is_some());
    assert_eq!(list(&world, false, Some("PEAR")).await.messages.len(), 1);
    assert_eq!(list(&world, false, Some("secret")).await.messages.len(), 0);
    // The other person's ID: not found, and nothing changes, also beside an own one.
    let theirs = made[3];
    let get = GetMessageRequest { message_id: theirs };
    let answer = world
        .module
        .get_message(&mut context, &call(false), get)
        .await;
    assert!(format!("{answer:?}").contains("NotFound"), "{answer:?}");
    let refused = mark(&world, false, vec![made[0], theirs]).await;
    assert!(refused.unwrap_err().contains("NotFound"));
    assert_eq!(world.count("message WHERE read_at IS NOT NULL"), "0");
    assert_eq!(mark(&world, false, vec![made[0]]).await, Ok(2));
    assert_eq!(mark(&world, false, vec![made[0]]).await, Ok(2));
    assert_eq!(list(&world, true, None).await.unread_count, 1);
    let status = GetStatusRequest {
        party_id: None,
        message_id: Some(made[0]),
        page_size: None,
        page_token: None,
    };
    let staff = Ask::new(op::GetStatus::OPERATION, Caller::Staff).unwrap();
    let staff = Admitted::check(&staff.call().unwrap()).unwrap();
    let seen = world.module.get_status(&mut context, &staff, status).await;
    assert_eq!(seen.unwrap().statuses[0].state, MessageState::Read);
}

async fn letter(world: &World) -> MessageId {
    let mut notice = rule("letter", MessageTopic::Service, &[]);
    notice.placeholders = vec![("note".into(), messages::Kind::Text)];
    world.book.add("none", notice);
    let party = person(world, false).await;
    world.files.0.lock().unwrap().insert("doc-1".into(), 'a');
    let request = SendRequest {
        template_key: Code::parse("letter").unwrap(),
        party_id: Some(party),
        number: None,
        code: None,
        subject_ref: None,
        language: None,
        values: vec![text("note", "statement")],
        document_refs: vec![Token::parse("doc-1").unwrap()],
    };
    let ask = Ask::new(op::Send::OPERATION, Caller::System).unwrap();
    let ask = ask.from_module(kit_contract::Module::Identity);
    let key = UuidText::parse("01900000-0000-7000-8000-000000000077").unwrap();
    let admitted = Admitted::check(&ask.call().unwrap().with_key(key)).unwrap();
    let mut context = world.context();
    let sent = world.module.send(&mut context, &admitted, request).await;
    sent.unwrap().message_id.unwrap()
}

async fn document(world: &World, another: bool, id: MessageId) -> String {
    let request = GetDocumentRequest {
        message_id: id,
        document_ref: Token::parse("doc-1").unwrap(),
        reason_code: None,
    };
    let mut context = world.context();
    let admitted = call(another);
    let module = &world.module;
    let answer = module.get_document(&mut context, &admitted, request).await;
    format!("{answer:?}")
}

// Verifies: MSG-051, MSG-052, MSG-053.
// Example: MSG-052/a.
#[tokio::test]
async fn a_document_goes_only_to_its_owner_and_only_unchanged() {
    let world = World::new().await;
    let id = letter(&world).await;
    person(&world, true).await;
    assert!(document(&world, false, id).await.contains("Ok"));
    assert!(document(&world, true, id).await.contains("NotFound"));
    world.files.0.lock().unwrap().insert("doc-1".into(), 'b');
    let damaged = document(&world, false, id).await;
    assert!(damaged.contains("WLT-2257"), "{damaged}");
    let alerts = "SELECT count(*) FROM message.kit_jobs WHERE key LIKE 'document:%'";
    assert_eq!(world.db.ask(alerts), "1");

    let confirm = async |another: bool| {
        let admitted = call::<op::ConfirmRead>(another);
        let (module, admitted) = (&world.module, &admitted);
        let mut context = world.context();
        let cause = kit_db::Cause::operation("message.ConfirmRead");
        let done = context
            .transaction_boxed(cause, |tx| {
                Box::pin(async move {
                    let request = ConfirmReadRequest { message_id: id };
                    module
                        .confirm_read(tx, admitted, request)
                        .await
                        .map_err(Refused)
                })
            })
            .await;
        done.map(|done| done.letter.confirmed_at)
            .map_err(|Refused(refused)| format!("{refused:?}"))
    };
    assert!(confirm(true).await.unwrap_err().contains("NotFound"));
    let first = confirm(false).await.unwrap();
    assert!(first.is_some());
    assert_eq!(confirm(false).await.unwrap(), first);
    let again = "UPDATE message.document SET confirmed_at = now() + interval '1 day'";
    assert!(world.by_hand(again).is_err());
    let rewrite = "UPDATE message.message SET sealed = '\\x01'";
    assert!(world.by_hand(rewrite).is_err());

    let party = call::<op::ListInbox>(false).principal().party().unwrap();
    let mut context = world.context();
    assert_eq!(world.module.remove_old(&mut context).await.unwrap(), 0);
    world.module.erase_party(&mut context, party).await.unwrap();
    assert_eq!(list(&world, false, None).await.messages.len(), 0);
    assert_eq!(world.count("message WHERE length(sealed) > 0"), "0");
    assert!(document(&world, false, id).await.contains("NotFound"));
}

// Verifies: CNS-045, CNS-047.
#[tokio::test]
async fn the_part_of_a_copy_holds_the_rows_of_its_person_and_one_file_for_a_request() {
    let world = World::new().await;
    world
        .book
        .add("news", rule("news", MessageTopic::Service, &[]));
    let (me, other) = (person(&world, false).await, person(&world, true).await);
    let mut context = world.context();
    for (id, party, note) in [("evt_1", me, "apples"), ("evt_2", other, "secret")] {
        let mut event = happening(id, party, note);
        event.event = "news".into();
        world.module.take_event(&mut context, &event).await.unwrap();
    }
    let part = world.module.personal_part(&mut context, me).await.unwrap();
    let text = part.to_string();
    assert_eq!(part["messages"].as_array().unwrap().len(), 1);
    assert!(
        text.contains("apples") && !text.contains("secret"),
        "{text}"
    );
    assert!(!text.contains(&other.to_string()), "{text}");

    let request = "01900000-0000-7000-8000-000000000001";
    let (first, second) = ("a".repeat(32), "b".repeat(32));
    let module = &world.module;
    let made = module.part_file(&mut context, request, me, &first).await;
    let again = module.part_file(&mut context, request, me, &second).await;
    assert_eq!(made, again);
    assert_eq!(made.unwrap().reference, first);
    // Another person does not get the file of this request.
    let theirs = module
        .part_file(&mut context, request, other, &second)
        .await;
    assert_eq!(theirs, None);
    module
        .part_marked(&mut context, request, false)
        .await
        .unwrap();
    assert_eq!(
        module.part_standing(&mut context, request).await,
        Some(Some(first))
    );
    module
        .part_marked(&mut context, request, true)
        .await
        .unwrap();
    assert_eq!(
        module.part_standing(&mut context, request).await,
        Some(None)
    );
    // A request that ended before any part was asked for takes no file later.
    let late = "01900000-0000-7000-8000-000000000002";
    module.part_closed(&mut context, late, me).await.unwrap();
    module.part_closed(&mut context, late, me).await.unwrap();
    let after = module.part_file(&mut context, late, me, &second).await;
    assert!(after.unwrap().removed);
}
