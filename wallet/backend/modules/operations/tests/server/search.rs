// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Search: exact values, limits, and the records that stay closed.

use kit_contract::{Halt, PersonalText, Refusal, UuidText};
use kit_errors::GeneralError;
use operations::{
    OpsApi, OpsError, OpsSearchKind, SearchCustomersRequest, SearchCustomersResponse, op,
};

use crate::world::{ME, OTHER, PARTY, World, keyed, staff};

type Found = Result<SearchCustomersResponse, Halt<OpsError>>;

async fn ask(
    world: &World,
    rights: &[&str],
    kind: OpsSearchKind,
    value: &str,
    name: Option<&str>,
) -> Found {
    let request = SearchCustomersRequest {
        kind,
        value: PersonalText::new(value.to_owned()),
        name_part: name.map(|name| PersonalText::new(name.to_owned())),
    };
    let admitted = staff::<op::SearchCustomers>(ME, rights);
    let mut context = world.context();
    let module = &world.module;
    module
        .search_customers(&mut context, &admitted, request)
        .await
}

async fn phone(world: &World) -> Found {
    let right = ["wallet.ops.search"];
    ask(world, &right, OpsSearchKind::Phone, "+251900000000", None).await
}

fn is(found: &Found, wanted: OpsError) -> bool {
    let wanted: Halt<OpsError> = wanted.into();
    found.as_ref().err().map(|e| format!("{e:?}")) == Some(format!("{wanted:?}"))
}

// Verifies: OPS-010.
#[tokio::test]
async fn only_an_exact_value_is_searched() {
    use OpsSearchKind as Kind;
    let world = World::new().await;
    let right = ["wallet.ops.search"];
    let refused = [
        (Kind::Phone, "+2519000", None),
        (Kind::Phone, "+25190000000*", None),
        (Kind::Phone, "+251900000000", Some("Alm")),
        (Kind::IdentityNumber, "AB%23456", None),
        (Kind::IdentityNumber, "AB12", None),
        (Kind::WalletNumber, "1234_678", None),
        (Kind::CardLastFour, "4821", None),
        (Kind::CardLastFour, "4821", Some("Al")),
        (Kind::CardLastFour, "4821", Some("A%m%")),
        (Kind::CardLastFour, "821", Some("Alm")),
        (Kind::MovementReference, "mov_01m8", None),
        (Kind::PartyId, "pty_", None),
    ];
    for (kind, value, name) in refused {
        let found = ask(&world, &right, kind, value, name).await;
        assert!(is(&found, OpsError::SearchNotExact), "{kind:?} {value}");
    }
    let card = ask(&world, &right, Kind::CardLastFour, "4821", Some("Alm")).await;
    assert!(card.is_ok());
    assert!(
        ask(&world, &right, Kind::PartyId, PARTY, None)
            .await
            .is_ok()
    );
}

// Verifies: OPS-011.
// Example: OPS-011/a.
#[tokio::test]
async fn at_most_twenty_entries_and_no_total() {
    let world = World::new().await;
    *world.others.found.lock().unwrap() = 31;
    assert_eq!(phone(&world).await.unwrap().matches.len(), 20);
    let kept = world.db.ask("SELECT results FROM operations.search_result");
    assert_eq!(kept, "20");
}

// Verifies: OPS-012.
#[tokio::test(flavor = "multi_thread")]
async fn the_searches_of_a_day_are_counted_and_limited() {
    let world = World::new().await;
    for _ in 0..19 {
        phone(&world).await.unwrap();
    }
    let (first, second) = tokio::join!(phone(&world), phone(&world));
    assert_eq!(
        [first.is_ok(), second.is_ok()]
            .iter()
            .filter(|ok| **ok)
            .count(),
        1
    );
    let refused = if first.is_err() { first } else { second };
    assert!(is(&refused, OpsError::SearchLimit));
    assert_eq!(*world.others.alerts.lock().unwrap(), ["WLT-2504"]);
    assert_eq!(world.db.ask("SELECT count(*) FROM operations.search"), "20");
    let kept = "SELECT string_agg(s::text, '') FROM operations.search AS s";
    assert!(!world.db.ask(kept).contains("251900000000"));
}

fn write_as_the_module(world: &World, statement: &str) -> Result<String, String> {
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'ops.SearchCustomers', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let role = "SET LOCAL ROLE operations_write";
    world
        .db
        .psql("postgres", &["BEGIN", cause, role, statement, "COMMIT"])
}

// Verifies: OPS-012.
#[tokio::test]
async fn the_database_refuses_more_searches_whoever_writes() {
    let world = World::new().await;
    let insert = "INSERT INTO operations.search SELECT gen_random_uuid(), 'stf_x', 'phone', \
                  20, now() - interval '3 days' FROM generate_series(1, 25)";
    write_as_the_module(&world, insert).unwrap();
    assert_eq!(world.db.ask("SELECT count(*) FROM operations.search"), "20");
    for change in [
        "DELETE FROM operations.search",
        "UPDATE operations.search SET at = now()",
    ] {
        assert!(write_as_the_module(&world, change).is_err(), "{change}");
    }
}

fn link(world: &World, person: &str, kind: &str, unit: &str, until: &str) {
    let row = format!(
        "INSERT INTO operations.staff_link VALUES (gen_random_uuid(), '{person}', '{PARTY}', \
         '{kind}', '{unit}', now() - interval '2 days', {until})"
    );
    write_as_the_module(world, &row).unwrap();
}

// Verifies: OPS-017.
// Example: OPS-017/a.
#[tokio::test]
async fn the_own_record_and_that_of_a_relative_or_colleague_stay_closed() {
    for (person, kind, unit, closed) in [
        (ME, "own", "south", true),
        (ME, "relative", "south", true),
        (OTHER, "own", "north", true),
        (OTHER, "own", "south", false),
        (OTHER, "relative", "north", false),
    ] {
        let world = World::new().await;
        *world.others.found.lock().unwrap() = 1;
        link(&world, person, kind, unit, "NULL");
        let found = phone(&world).await;
        let own = is(&found, OpsError::OwnOrRelatedRecord);
        assert_eq!((own, found.is_err()), (closed, closed), "{person} {kind}");
        let events = world.db.ask("SELECT count(*) FROM operations.kit_outbox");
        assert_eq!(events, if closed { "1" } else { "0" });
        assert_eq!(world.db.ask("SELECT count(*) FROM operations.search"), "1");
    }
}

// Verifies: OPS-017.
#[tokio::test]
async fn an_ended_link_opens_the_record_and_an_unknown_unit_closes_all() {
    let world = World::new().await;
    *world.others.found.lock().unwrap() = 1;
    link(&world, ME, "relative", "north", "now() - interval '1 day'");
    phone(&world).await.unwrap();
    *world.others.unit.lock().unwrap() = None;
    let wanted: Halt<OpsError> = Refusal::from(GeneralError::NotAllowed).into();
    let found = phone(&world).await.unwrap_err();
    assert_eq!(format!("{found:?}"), format!("{wanted:?}"));
}

// Verifies: OPS-018.
#[tokio::test]
async fn a_protected_record_needs_the_right_for_it() {
    let world = World::new().await;
    *world.others.found.lock().unwrap() = 1;
    *world.others.protected.lock().unwrap() = true;
    assert!(is(&phone(&world).await, OpsError::ProtectedRecord));
    assert_eq!(*world.others.alerts.lock().unwrap(), ["WLT-2508"]);
    let rights = ["wallet.ops.search", "wallet.ops.view.protected"];
    let found = ask(&world, &rights, OpsSearchKind::PartyId, PARTY, None).await;
    assert_eq!(found.unwrap().matches.len(), 1);
}

// Verifies: OPS-012.
#[tokio::test]
async fn a_search_that_breaks_off_is_counted_and_answers_nothing() {
    let world = World::new().await;
    *world.others.down.lock().unwrap() = true;
    assert!(phone(&world).await.is_err());
    assert_eq!(world.db.ask("SELECT count(*) FROM operations.search"), "1");
}

// Verifies: OPS-012.
#[tokio::test]
async fn a_key_repeated_with_other_content_is_refused() {
    let world = World::new().await;
    let key = UuidText::parse("00000000-0000-4000-8000-0000000000aa").unwrap();
    let mut found = Vec::new();
    for value in ["+251900000000", "+251900000000", "+251900000001"] {
        let request = SearchCustomersRequest {
            kind: OpsSearchKind::Phone,
            value: PersonalText::new(value.to_owned()),
            name_part: None,
        };
        let admitted = keyed::<op::SearchCustomers>(ME, &["wallet.ops.search"], key.clone());
        let mut context = world.context();
        let module = &world.module;
        found.push(
            module
                .search_customers(&mut context, &admitted, request)
                .await,
        );
    }
    assert!(found[0].is_ok() && found[1].is_ok());
    let reused: Halt<OpsError> = Refusal::from(GeneralError::KeyReused).into();
    let last = found[2].as_ref().unwrap_err();
    assert_eq!(format!("{last:?}"), format!("{reused:?}"));
    let kept = world
        .db
        .ask("SELECT string_agg(content::text, '') FROM operations.request");
    assert!(!kept.contains("251900000000"));
}

// Verifies: OPS-012, OPS-070.
#[tokio::test]
async fn a_repeated_search_is_recorded_and_counted_again() {
    let world = World::new().await;
    *world.others.found.lock().unwrap() = 1;
    let request = SearchCustomersRequest {
        kind: OpsSearchKind::Phone,
        value: PersonalText::new("+251900000000".to_owned()),
        name_part: None,
    };
    let key = UuidText::parse("00000000-0000-4000-8000-000000000077").unwrap();
    let admitted = keyed::<op::SearchCustomers>(ME, &["wallet.ops.search"], key);
    let mut context = world.context();
    for _ in 0..2 {
        let found = world
            .module
            .search_customers(&mut context, &admitted, request.clone())
            .await;
        assert_eq!(found.unwrap().matches.len(), 1);
    }
    let shown = "SELECT count(*) FROM operations.audit WHERE action = 'ops.SearchCustomers'";
    assert_eq!(world.db.ask(shown), "2");
    assert_eq!(world.db.ask("SELECT count(*) FROM operations.search"), "2");
}
