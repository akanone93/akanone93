// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One-time codes to a number.

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Code, Declared, Halt, PersonalText, UuidText};
use messages::{Answer, Kind, MessageApi, MessageChannel::Sms, MessageTopic, SendRequest, op};

use crate::world::{World, rule};

const NUMBER: &str = "+99900011122";

async fn world() -> World {
    let world = World::new().await;
    let mut code = rule("code_recovery", MessageTopic::Security, &[Sms]);
    code.placeholders = ["code", "purpose", "note"]
        .map(|name| (name.into(), Kind::Text))
        .into();
    world.book.add("none", code);
    let text = "Code {code} for {purpose}: {note}.";
    world.book.text_of("code_recovery", Sms, "en", text);
    world
}

fn request(number: &str, code: &str) -> SendRequest {
    SendRequest {
        template_key: Code::parse("code_recovery").unwrap(),
        party_id: None,
        number: Some(PersonalText::new(number.into())),
        code: Some(PersonalText::new(code.into())),
        subject_ref: None,
        language: None,
        values: vec![
            crate::intake::text("note", "access"),
            crate::intake::text("purpose", "sign-in"),
        ],
        document_refs: vec![],
    }
}

async fn ask(
    world: &World,
    key: u8,
    request: SendRequest,
) -> Result<(), Halt<messages::MessageError>> {
    let ask = Ask::new(op::Send::OPERATION, Caller::System).unwrap();
    let call = ask
        .from_module(kit_contract::Module::Identity)
        .call()
        .unwrap();
    let key = format!("01900000-0000-7000-8000-0000000000{key:02}");
    let call = call.with_key(UuidText::parse(&key).unwrap());
    let admitted = Admitted::<op::Send>::check(&call).unwrap();
    let mut context = world.context();
    let answer = world.module.send(&mut context, &admitted, request).await;
    answer.map(|answer| assert_eq!(answer.message_id, None))
}

// Verifies: MSG-047, MSG-048.
// Example: MSG-047/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_flood_for_one_number_gets_only_as_many_codes_as_the_limit() {
    let world = world().await;
    let flood = tokio::join!(
        ask(&world, 1, request(NUMBER, "111111")),
        ask(&world, 2, request(NUMBER, "222222")),
        ask(&world, 3, request(NUMBER, "333333")),
        ask(&world, 4, request(NUMBER, "444444")),
        ask(&world, 5, request(NUMBER, "555555")),
    );
    let all = [flood.0, flood.1, flood.2, flood.3, flood.4];
    assert_eq!(all.iter().filter(|answer| answer.is_ok()).count(), 3);
    assert_eq!(world.providers[1].sent(), 3);
    for refused in all.into_iter().filter_map(Result::err) {
        let shown = format!("{refused:?}");
        assert!(
            shown.contains("WLT-2253") && !shown.contains(NUMBER),
            "{shown}"
        );
    }
    ask(&world, 9, request("+99900011133", "123456"))
        .await
        .unwrap();
}

// Verifies: MSG-048, MSG-002.
#[tokio::test]
async fn neither_number_nor_code_is_stored_and_a_repeat_sends_nothing() {
    let world = world().await;
    ask(&world, 1, request(NUMBER, "918273")).await.unwrap();
    ask(&world, 1, request(NUMBER, "918273")).await.unwrap();
    assert_eq!(world.providers[1].sent(), 1);
    let other = ask(&world, 1, request("+99900011133", "918273")).await;
    assert!(format!("{other:?}").contains("0007"), "{other:?}");
    for table in [
        "message",
        "delivery",
        "withheld",
        "code_counter",
        "code_send",
        "kit_outbox",
    ] {
        let found = world.db.ask(&format!(
            "SELECT count(*) FROM message.{table} AS t \
             WHERE t::text LIKE '%918273%' OR t::text LIKE '%99900011122%'"
        ));
        assert_eq!(found, "0", "{table}");
    }
}

// Verifies: MSG-048, MSG-016.
#[tokio::test]
async fn refused_everywhere_is_said_and_unclear_stays_unknown() {
    let world = world().await;
    let [_, first, second] = &world.providers[..] else {
        unreachable!()
    };
    first.sends.lock().unwrap().push_back(Some(Answer::Refused));
    second
        .sends
        .lock()
        .unwrap()
        .push_back(Some(Answer::Refused));
    let refused = ask(&world, 1, request(NUMBER, "123456")).await;
    assert!(format!("{refused:?}").contains("WLT-2258"), "{refused:?}");
    first.sends.lock().unwrap().push_back(None);
    first.states.lock().unwrap().push_back(Answer::Unclear);
    let unknown = ask(&world, 2, request(NUMBER, "123456")).await;
    assert!(matches!(unknown, Err(Halt::Unknown(_))), "{unknown:?}");
    assert_eq!(
        second.sent(),
        1,
        "no second provider while the first is unclear"
    );
    for hostile in [request("12", "123456"), request(NUMBER, "12 34")] {
        let answer = ask(&world, 3, hostile).await.unwrap_err();
        assert!(!format!("{answer:?}").contains("12 34"));
    }
}
