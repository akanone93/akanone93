// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the database refuses to the module itself, a stop after each step, and what movement
//! tells afterwards.

use kit_contract::Caller;
use kit_events::{Definer, Envelope, Handled, News, Sender};
use kit_ids::{CellId, MovementId, QuoteId};
use serde_json::{Value, json};
use transfers::*;

use crate::world::*;

fn account() -> Value {
    json!({"bankAccount": {"bankCode": "BANKA", "number": "100200301"}})
}

// Verifies: TRF-002, TRF-012, TRF-029 (S).
#[tokio::test(flavor = "multi_thread")]
async fn the_module_cannot_write_around_its_own_rules() {
    let world = World::new().await;
    let near = json!({"receiver": account(), "name": "Abeb Bekele"});
    let check = world.check(1, near).await.unwrap().check.check_id;
    world.payee(5, BOB, 1, true);
    let (mine, theirs) = (
        world
            .db
            .ask("SELECT id FROM transfer.payee WHERE kind = 'bank_account'"),
        payee_id(5),
    );
    let check = check.as_str();
    let prepared = |quote: u32, payee: &str, kind: &str, confirmed: bool| {
        format!(
            "INSERT INTO transfer.prepared (quote_id, party_id, payee_id, check_id, confirmed, \
             movement_type, amount, currency) VALUES ('qte_01m8qedc00e00800000000{quote:04}', \
             '{ME}', {payee}, {check}, {confirmed}, '{kind}', 100, 'ETB')",
            check = if payee == "NULL" {
                "NULL".to_owned()
            } else {
                format!("'{check}'")
            },
        )
    };
    let quoted = format!("'{mine}'");
    let other = format!("'{theirs}'");
    let attempts = [
        // A name that differs, not confirmed; a payee of somebody else; no payee at all.
        prepared(1, &quoted, "instant_out", false),
        prepared(2, &other, "instant_out", true),
        prepared(3, "NULL", "p2p_transfer", true),
        format!("UPDATE transfer.payee SET payment_count = 5 WHERE id = '{mine}'"),
        format!("UPDATE transfer.payee SET state = 'confirmed' WHERE id = '{mine}'"),
        format!("UPDATE transfer.payee SET owner_party_id = '{ME}' WHERE id = '{theirs}'"),
        format!("UPDATE transfer.payee SET value_hash = sha256('x') WHERE id = '{mine}'"),
        format!("UPDATE transfer.payee SET masked = '100200301' WHERE id = '{mine}'"),
        format!("UPDATE transfer.payee SET last_check_id = '{check}' WHERE id = '{theirs}'"),
        format!("DELETE FROM transfer.payee WHERE id = '{mine}'"),
        "UPDATE transfer.name_check SET result = 'match'".to_owned(),
        "DELETE FROM transfer.name_check".to_owned(),
        "DELETE FROM transfer.lookup".to_owned(),
        "UPDATE transfer.request_key SET answer = NULL, content_hash = sha256('x')".to_owned(),
        format!(
            "INSERT INTO transfer.name_check (id, payee_id, party_id, result, target_hash) \
             VALUES (gen_random_uuid(), '{theirs}', '{ME}', 'match', sha256('x'))"
        ),
        "INSERT INTO transfer.completed (quote_id) VALUES ('qte_01m8qedc00e008000000000009')"
            .to_owned(),
    ];
    for statement in attempts {
        assert_ne!(world.as_module(&statement), "", "{statement}");
    }
    assert_eq!((world.count("prepared"), world.count("completed")), (0, 0));
    assert_eq!(
        world.as_module(&prepared(4, &quoted, "instant_out", true)),
        ""
    );
}

/// Makes the database stop the work at this statement on this table, or lets it go on.
fn stop(world: &World, table: &str, on: Option<&str>) {
    world.owner(&match on {
        Some(event) => format!(
            "CREATE OR REPLACE FUNCTION transfer.stop_here() RETURNS trigger LANGUAGE plpgsql AS \
             $f$ BEGIN RAISE EXCEPTION 'stopped'; END $f$; CREATE TRIGGER stop_here BEFORE \
             {event} ON transfer.{table} FOR EACH ROW EXECUTE FUNCTION transfer.stop_here()"
        ),
        None => format!("DROP TRIGGER stop_here ON transfer.{table}"),
    });
}

// Verifies: TRF-029 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_after_any_step_is_finished_by_the_same_request() {
    let world = World::new().await;
    let steps = [
        ("request_key", "INSERT"),
        ("payee", "INSERT"),
        ("name_check", "INSERT"),
        ("payee", "UPDATE"),
        ("prepared", "INSERT"),
        ("request_key", "UPDATE"),
    ];
    for (key, (table, event)) in (1..).zip(steps) {
        let number = format!("1002003{:02}", key * 2 + 11);
        let receiver = json!({"bankAccount": {"bankCode": "BANKA", "number": number}});
        let asked = payment(receiver, 500);
        let before = world.count("prepared");
        stop(&world, table, Some(event));
        let stopped = code(world.prepare(key, asked.clone()).await);
        assert_eq!(stopped, "WLT-0010", "{table} {event}");
        stop(&world, table, None);
        let first = world.prepare(key, asked.clone()).await.unwrap();
        let again = world.prepare(key, asked).await.unwrap();
        assert_eq!(
            first.quote.quote_id, again.quote.quote_id,
            "{table} {event}"
        );
        assert_eq!(world.count("prepared"), before + 1, "{table} {event}");
        assert_eq!(world.count("payee"), key, "{table} {event}");
    }
}

// Verifies: TRF-001 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_payee_counts_a_completed_movement_once_and_no_other() {
    let world = World::new().await;
    let asked = payment(json!({ "phone": phone(1) }), 500);
    let quote = world.prepare(1, asked).await.unwrap().quote.quote_id;
    let movement = MovementId::parse("mov_01m8qedc00e008000000000001").unwrap();
    let other = MovementId::parse("mov_01m8qedc00e008000000000002").unwrap();
    let unknown = QuoteId::parse("qte_01m8qedc00e008000000000999").unwrap();
    let mut context = world.context();
    let module = &world.module;
    module
        .movement_completed(&mut context, unknown, movement)
        .await
        .unwrap();
    assert_eq!(world.count("completed"), 0);
    module
        .movement_completed(&mut context, quote, movement)
        .await
        .unwrap();
    module
        .movement_completed(&mut context, quote, movement)
        .await
        .unwrap();
    module
        .movement_completed(&mut context, quote, other)
        .await
        .unwrap();
    let told = world
        .db
        .ask("SELECT state || ' ' || payment_count FROM transfer.payee");
    assert_eq!(told, "confirmed 1");
    assert_eq!(world.count("completed"), 1);
}

// Verifies: TRF-004 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_caller_for_somebody_else_keeps_nothing() {
    let world = World::new().await;
    world.around.state().may_act = Some(false);
    let mut context = world.context();
    let admitted = admitted::<op::ListPayees>(Caller::Business, 1);
    let listed = world
        .module
        .list_payees(&mut context, &admitted, request(json!({})));
    assert_eq!(code(listed.await), "WLT-1318");
}

fn news(sequence: u8, name: &str, data: &str) -> News {
    let cell = "cel_01jv000000e00800000000000c";
    let text = format!(
        r#"{{"specversion":"1.0","id":"evt_01jv000000e0080000000000{sequence:02}",
        "type":"movement.{name}.v1","source":"{cell}/movement","subject":"mov_01m8qedc00e008000000000001",
        "time":"2026-03-10T09:00:00.000Z","sequence":"{sequence}",
        "cause":"cau_01jv000000e00800000000000a",
        "traceparent":"00-0123456789abcdef0123456789abcdef-0123456789abcdef-01",
        "data":{data}}}"#
    );
    let envelope = Envelope::read(text.as_bytes()).unwrap();
    let definers = [Definer {
        module: "movement",
        schema: "movement",
    }];
    Sender::new(CellId::parse(cell).unwrap(), &definers)
        .accept(envelope)
        .unwrap()
}

// Verifies: TRF-013 (I).
#[tokio::test(flavor = "multi_thread")]
async fn the_events_of_movement_complete_the_evidence_once() {
    let world = World::new().await;
    let asked = payment(json!({ "phone": phone(1) }), 500);
    let quote = world.prepare(1, asked).await.unwrap().quote.quote_id;
    let mut context = world.context();
    let module = &world.module;
    let broken = format!(r#"{{"quoteId":"{quote}","movementId":"x"}}"#);
    let refused = module
        .movement_news(&mut context, &news(1, "completed", &broken))
        .await;
    assert_eq!(code(refused), "WLT-0002");
    assert_eq!(world.count("movement_link"), 0);
    let data = format!(r#"{{"quoteId":"{quote}","movementId":"mov_01m8qedc00e008000000000001"}}"#);
    let event = news(2, "completed", &data);
    let first = module.movement_news(&mut context, &event).await.unwrap();
    let again = module.movement_news(&mut context, &event).await.unwrap();
    assert_eq!((first, again), (Handled::Now(()), Handled::Before));
    assert_eq!(
        (world.count("movement_link"), world.count("completed")),
        (1, 1)
    );
    for table in ["prepared", "movement_link", "completed"] {
        let removed = world.as_module(&format!("DELETE FROM transfer.{table}"));
        assert!(removed.contains("permission denied"), "{table}: {removed}");
    }
}
