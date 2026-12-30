// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! External codes, the masked record of an attempt and personal data for a model.

use connectors::{
    CallDirectRequest, ConnectorAnswerClass as Class, ConnectorApi, ConnectorAttemptKind, Masking,
    Message, OpenMessageRequest, op,
};
use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Code, Module, UuidText};

use crate::calls::{admitted, direct};
use crate::sim::reply;
use crate::world::{World, good, registration};

fn translating() -> connectors::Registration {
    let mut registration = registration("net-a");
    registration.rules.translations = vec![connectors::Translation {
        code: "AC04".to_owned(),
        reason: "ACCOUNT_CLOSED".to_owned(),
        text_key: "external.account_closed".to_owned(),
    }];
    registration
}

async fn ready(registration: connectors::Registration) -> World {
    let world = World::new().await;
    *world.around.sim.health.lock().unwrap() = Some(good(&registration));
    world.open_with(&registration).await;
    world
}

async fn call(world: &World, request: CallDirectRequest) -> Result<(), String> {
    let mut ctx = world.context();
    let caller = admitted::<op::CallDirect>(Module::Movement);
    let done = world.module.call_direct(&mut ctx, &caller, request).await;
    done.map(drop).map_err(|halt| format!("{halt:?}"))
}

fn refused(code: &str) -> connectors::Reply {
    let mut answer = reply(Class::Refused, None);
    answer.external_code = Some(code.to_owned());
    answer
}

fn reasons(world: &World) -> String {
    world.db.ask(
        "SELECT coalesce(string_agg(external_code || '=' || coalesce(reason, '-'), ' ' \
         ORDER BY external_code), '') FROM connector.call",
    )
}

// Verifies: CNX-060, CNX-061.
#[tokio::test]
async fn codes_are_translated_and_an_unknown_one_is_told_once_a_day() {
    let world = ready(translating()).await;
    for (n, code) in [(1, "AC04"), (2, "XX99"), (3, "XX99")] {
        *world.around.sim.answer.lock().unwrap() = Some(refused(code));
        let done = call(&world, direct(&world, n, "SendNotice", "{}")).await;
        let done = done.unwrap_err();
        assert!(
            done.contains("ExternalRefused") || done.contains("1605"),
            "{done}"
        );
    }
    assert_eq!(
        reasons(&world),
        "AC04=ACCOUNT_CLOSED XX99=EXTERNAL_REFUSED XX99=EXTERNAL_REFUSED"
    );
    let told = "SELECT count(*) FROM connector.open_item WHERE kind = 'code_unmapped'";
    assert_eq!(world.db.ask(told), "1");
    assert_eq!(world.db.ask("SELECT count(*) FROM connector.unmapped"), "1");
    // A code that reads as text is no code: the answer is unreadable and nothing keeps it.
    *world.around.sim.answer.lock().unwrap() = Some(refused("Jane Doe 0911223344"));
    let done = call(&world, direct(&world, 4, "SendNotice", "{}")).await;
    let done = done.unwrap_err();
    assert!(done.contains("Unknown") || done.contains("1604"), "{done}");
    let kept = "SELECT count(*) FROM connector.attempt WHERE external_code LIKE '%Jane%'";
    assert_eq!(world.db.ask(kept), "0");
    // The translation arrives with a release, and the item closes by itself.
    let mut translated = translating();
    let mut new = translated.rules.translations[0].clone();
    "XX99".clone_into(&mut new.code);
    translated.rules.translations.push(new);
    world
        .release(&translated, connectors::ConnectorUse::Active)
        .await
        .unwrap();
    let closed = "SELECT state || ' ' || reason_code || ' ' || (decided_by IS NULL)::text \
                  FROM connector.open_item WHERE kind = 'code_unmapped'";
    assert_eq!(world.db.ask(closed), "decided translated true");
    // Every attempt is part of the trace of its call (CNX-080).
    let untraced = "SELECT count(*) FROM connector.attempt WHERE trace IS NULL";
    assert_eq!(world.db.ask(untraced), "0");
}

// Verifies: CNX-080, CNX-082.
#[tokio::test]
async fn an_attempt_is_recorded_and_shown_only_masked() {
    let world = ready(translating()).await;
    let message = |sent, body: &str| Message {
        sent,
        at: "2026-12-01T09:15:04.120Z".to_owned(),
        sha256: "a".repeat(64),
        body_parts: vec![body.to_owned()],
    };
    let mut answer = refused("AC04");
    answer.record = Some(Box::new(Masking {
        request_hash: "b".repeat(64),
        answer_hash: "c".repeat(64),
        masked: vec![
            message(true, "{\"account\":\"....\"}"),
            message(false, "{\"mail\":\"jane@example.org\"}"),
        ],
    }));
    *world.around.sim.answer.lock().unwrap() = Some(answer);
    let done = call(&world, direct(&world, 1, "SendNotice", "{}")).await;
    assert!(done.is_err());
    let row = world.db.ask(
        "SELECT external_code || ' ' || (request_hash IS NOT NULL) || (answer_hash IS NOT NULL) \
         || (masked::text NOT LIKE '%jane%') FROM connector.attempt",
    );
    assert_eq!(row, "AC04 truetruetrue");
    let id = world.db.ask("SELECT id FROM connector.call");
    let request = OpenMessageRequest {
        call_id: UuidText::parse(&id).unwrap(),
        kind: ConnectorAttemptKind::Request,
        number: 1,
        reason_code: Code::parse("dispute").unwrap(),
    };
    let ask = Ask::new(
        <op::OpenMessage as kit_contract::Declared>::OPERATION,
        Caller::Staff,
    )
    .unwrap();
    let staff: Admitted<op::OpenMessage> = crate::world::fresh(&ask);
    let opened = change!(world, op::OpenMessage, open_message, staff, request).unwrap();
    assert_eq!(opened.messages.len(), 2);
}

// Verifies: CNX-084.
#[tokio::test]
async fn personal_data_never_reaches_a_model() {
    let mut model = translating();
    model.types = vec!["assistant".to_owned()];
    for name in ["Answer", "Summarise"] {
        let offered = crate::world::operation(name, connectors::OperationKind::Reading);
        model.operations.push(offered);
    }
    let world = ready(model).await;
    let held = [
        "{\"text\":\"write to jane.doe@example.org\"}",
        "{\"text\":\"call +251 91 122 33 44\"}",
        "{\"text\":\"about mov_01m8qedc00e008000000000001\"}",
        "{\"text\":\"code 482913\"}",
        "{\"text\":\"jane\\u0040example.org\"}",
        "{\"amount\":1234567}",
    ];
    for (n, content) in (1..).zip(held) {
        let done = call(&world, direct(&world, n, "LookUpBill", content)).await;
        let done = done.unwrap_err();
        assert!(
            done.contains("ContentNotRedacted") || done.contains("WLT-1618"),
            "{content} {done}"
        );
    }
    assert_eq!(world.around.sim.received.lock().unwrap().len(), 0);
    let clean = "{\"text\":\"why was my payment of 12.50 held?\"}";
    drop(call(&world, direct(&world, 20, "LookUpBill", clean)).await);
    assert_eq!(world.around.sim.received.lock().unwrap().len(), 1);
}

// Verifies: CNX-113 (C, S).
#[tokio::test]
async fn a_register_of_reported_numbers_gets_the_number_and_never_a_name_or_a_story() {
    use connectors::OperationKind::{Effect, Reading};
    let mut register = translating();
    register.types = vec!["registry".to_owned()];
    for (name, kind) in [
        ("LookUpReported", Reading),
        ("EnterReported", Effect),
        ("WithdrawReported", Effect),
    ] {
        register
            .operations
            .push(crate::world::operation(name, kind));
    }
    let world = ready(register).await;
    let sent = || world.around.sim.received.lock().unwrap().len();
    let look = r#"{"institution":"BANKXX","number":"1000204"}"#;
    let whole = r#"{"institution":"BANKXX","number":"1000204000","reason":"used_for_fraud","reference":"cas_01m8qedc00e008000000000001"}"#;
    let more = |member: &str| whole.replace('}', &format!(",{member}}}"));
    let other = |from: &str, to: &str| whole.replace(from, to);
    let wrong = [
        ("LookUpReported", whole.to_owned()),
        (
            "LookUpReported",
            r#"{"institution":"BANKXX","number":"Jane Doe"}"#.to_owned(),
        ),
        (
            "LookUpReported",
            r#"{"institution":"BANKXX","number":"JaneDoeSmith"}"#.to_owned(),
        ),
        ("LookUpReported", "[]".to_owned()),
        ("EnterReported", look.to_owned()),
        ("EnterReported", more(r#""name":"Jane Doe""#)),
        ("EnterReported", more(r#""text":"took money""#)),
        (
            "EnterReported",
            other("used_for_fraud", "She took my money"),
        ),
        (
            "EnterReported",
            other("cas_01m8qedc00e008000000000001", "Jane Doe"),
        ),
        ("WithdrawReported", other("BANKXX", "Bank of Jane")),
    ];
    for (n, (operation, content)) in (1..).zip(&wrong) {
        let done = call(&world, direct(&world, n, operation, content)).await;
        let refused = done.unwrap_err();
        assert!(refused.contains("WLT-0002"), "{content}: {refused}");
    }
    assert_eq!(sent(), 0, "nothing left");
    for (n, operation, content) in [
        (20, "LookUpReported", look),
        (21, "EnterReported", whole),
        (22, "WithdrawReported", whole),
    ] {
        call(&world, direct(&world, n, operation, content))
            .await
            .unwrap();
    }
    assert_eq!(sent(), 3);
}
