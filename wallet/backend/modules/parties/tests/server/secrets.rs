// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What an attacker who holds the database, a moved value or a stalled key service gets.

use std::sync::Arc;
use std::time::Duration;

use aws_lc_rs::digest::{SHA256, digest};
use kit_contract::{Caller, Module, Value};
use kit_db::{Cause, DbError};
use kit_ids::Instant;
use parties::{PartyApi, op};
use serde_json::json;

use crate::world::{Stalled, World, admitted, local, request, system, told, write};

const PHONE: &str = "+251911223344";

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .flat_map(|b| [b >> 4, b & 0x0f])
        .filter_map(|h| char::from_digit(u32::from(h), 16))
        .collect()
}

async fn filled(world: &World) -> String {
    let party = world
        .person("Zerihun", "Wolde", "1987-11-23")
        .await
        .unwrap();
    for (kind, value) in [("PHONE", PHONE), ("EMAIL", "zerihun@example.test")] {
        let body = json!({"partyId": party, "type": format!("PARTY_CONTACT_TYPE_{kind}"),
            "value": value, "method": "PARTY_CONTACT_METHOD_OTP", "primary": true});
        write!(world, add_contact, system::<op::AddContact>(), body).unwrap();
    }
    let body = json!({"partyId": party, "identityNumber": {"register": "national",
        "number": "NID778899", "verified": true, "source": "register"}});
    write!(
        world,
        set_identity_number,
        system::<op::SetIdentityNumber>(),
        body
    )
    .unwrap();
    party
}

async fn found(world: &World, kind: &str, value: &str) -> usize {
    let staff = admitted::<op::FindByValue>(Caller::Staff, Module::Support, None).unwrap();
    let mut body = json!({"kind": format!("PARTY_VALUE_KIND_{kind}"), "value": value,
        "reasonCode": "support_case"});
    if kind == "IDENTITY_NUMBER" {
        body["register"] = Value::from("national");
    }
    let answer = world
        .parties
        .find_by_value(&mut world.context(), &staff, request(body))
        .await;
    told(answer).unwrap().matches.len()
}

// Verifies: PTY-010, PTY-011.
#[tokio::test]
async fn a_dump_shows_no_personal_value_and_no_hash_without_the_key() {
    let world = World::new().await;
    filled(&world).await;
    let mut dump = String::new();
    for table in [
        "party",
        "name",
        "name_part",
        "contact",
        "identity_number",
        "history",
        "reading",
    ] {
        let question = format!("SELECT string_agg(t::text, ' ') FROM party.{table} AS t");
        dump.push_str(&world.sql(&question));
    }
    let lower = dump.to_lowercase();
    let values = [
        PHONE,
        "251911223344",
        "zerihun",
        "wolde",
        "1987-11-23",
        "NID778899",
    ];
    for value in values {
        let value = value.to_lowercase();
        assert!(!lower.contains(&value), "{value}");
        assert!(!lower.contains(&hex(value.as_bytes())), "{value} as bytes");
        assert!(
            !lower.contains(&hex(digest(&SHA256, value.as_bytes()).as_ref())),
            "{value}"
        );
    }
    assert_eq!(found(&world, "PHONE", PHONE).await, 1);
    assert_eq!(found(&world, "EMAIL", "Zerihun@Example.test").await, 1);
    assert_eq!(found(&world, "IDENTITY_NUMBER", "nid 778-899").await, 1);
    // Nobody and somebody without the value give the same answer.
    assert_eq!(found(&world, "PHONE", "+251900000999").await, 0);
}

// Verifies: PTY-010.
#[tokio::test]
async fn a_value_moved_to_another_person_or_column_is_not_accepted() {
    let world = World::new().await;
    world.person("Abe", "Kebede", "1990-04-02").await.unwrap();
    world.person("Bel", "Tadesse", "1991-05-03").await.unwrap();
    let born = Some("1991-05-03");
    world
        .forced(
            "UPDATE party.name AS b SET given = a.given FROM party.name AS a
             WHERE a.party_id <> b.party_id",
        )
        .unwrap();
    let moved = world.search(&world.parties, &["Tadesse"], born).await;
    assert!(moved.is_err(), "{moved:?}");
    world
        .forced("UPDATE party.name SET given = family")
        .unwrap();
    let swapped = world
        .search(&world.parties, &["Kebede"], Some("1990-04-02"))
        .await;
    assert!(swapped.is_err(), "{swapped:?}");
}

// Verifies: PTY-012.
// Example: PTY-012/a.
#[tokio::test]
async fn a_search_needs_exact_parts_and_the_date_of_birth() {
    let settings = parties::Settings {
        search_max_results: 2,
        ..parties::Settings::default()
    };
    let world = World::with(settings, None, 1000).await;
    for _ in 0..3 {
        world.person("Abe", "Kébede", "1990-04-02").await.unwrap();
    }
    let born = Some("1990-04-02");
    let broad = [
        (vec!["Abe"], None),
        (vec!["Ab*"], born),
        (vec!["Ab%"], born),
        (vec!["A."], born),
        (vec![], born),
        (vec!["Abe"], Some("1990")),
    ];
    for (parts, born) in broad {
        let refused = world
            .search(&world.parties, &parts, born)
            .await
            .unwrap_err();
        assert!(refused.starts_with("WLT-1304"), "{parts:?}: {refused}");
    }
    assert_eq!(world.sql("SELECT count(*) FROM party.reading"), "0");
    let found = world
        .search(&world.parties, &["KEBEDE", "abe"], born)
        .await
        .unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].1, "Ab• Ké•");
    for (parts, born) in [
        (["Abe", "Other"], born),
        (["Abe", "Kebede"], Some("1990-04-03")),
    ] {
        assert_eq!(
            world.search(&world.parties, &parts, born).await.unwrap(),
            []
        );
    }
    let record = world.sql(
        "SELECT count(*) || ' ' || min(operation) || ' ' || min(reason_code) FROM party.reading",
    );
    assert_eq!(record, "2 party.SearchByName support_case");
    let gone = world.db.psql("postgres", &["DELETE FROM party.reading"]);
    assert!(gone.is_err());
}

// Verifies: PTY-016, PTY-017.
#[tokio::test]
async fn erasing_destroys_the_keys_and_only_where_it_may() {
    let world = World::new().await;
    let party = filled(&world).await;
    let born = Some("1987-11-23");
    assert_eq!(
        world
            .search(&world.parties, &["Wolde"], born)
            .await
            .unwrap()
            .len(),
        1
    );
    world.status(&party, "ACTIVE", "done").await.unwrap();
    assert!(
        world
            .erase(&party)
            .await
            .unwrap_err()
            .starts_with("WLT-1306")
    );
    world.status(&party, "CLOSED", "left").await.unwrap();
    let id = kit_ids::PartyId::parse(&party).unwrap();
    let hold = async |held: bool| {
        world
            .context()
            .transaction(Cause::operation("consent.Hold"), async |tx| {
                Ok::<_, DbError>(world.parties.note_legal_hold(tx, id, held).await.is_ok())
            })
            .await
            .unwrap()
    };
    assert!(hold(true).await);
    assert!(
        world
            .erase(&party)
            .await
            .unwrap_err()
            .starts_with("WLT-1306")
    );
    assert!(hold(false).await);
    world.erase(&party).await.unwrap();
    assert!(
        world
            .erase(&party)
            .await
            .unwrap_err()
            .starts_with("WLT-1300")
    );
    for table in ["name", "name_part", "contact", "identity_number", "history"] {
        assert_eq!(
            world.sql(&format!("SELECT count(*) FROM party.{table}")),
            "0",
            "{table}"
        );
    }
    let left = "SELECT num_nonnulls(contact_key, protected_key, dob, dob_hash) FROM party.party";
    assert_eq!(world.sql(left), "0");
    assert_eq!(
        world
            .search(&world.parties, &["Wolde"], born)
            .await
            .unwrap(),
        []
    );
    assert_eq!(found(&world, "PHONE", PHONE).await, 0);
    let back = world.forced("UPDATE party.party SET state = 'closed'");
    assert!(back.unwrap_err().contains("23514"));
}

// Verifies: PTY-014, PTY-015.
// Example: PTY-014/a.
#[tokio::test]
async fn without_the_key_service_nothing_is_returned_once_the_memory_has_passed() {
    let world = World::new().await;
    filled(&world).await;
    let born = Some("1987-11-23");
    let stalled = world.again(Arc::new(Stalled), Duration::from_millis(200));
    let refused = world.search(&stalled, &["Wolde"], born).await.unwrap_err();
    assert!(refused.starts_with("WLT-1305"), "{refused}");
    // A kept key serves for at most five minutes.
    let kept = world.again(
        local(&[1], &world.clock, &world.random, 1),
        Duration::from_secs(2),
    );
    for _ in 0..3 {
        world.search(&kept, &["Wolde"], born).await.unwrap();
    }
    world
        .clock
        .set(Instant::parse("2026-03-10T09:05:00.000Z").unwrap());
    world.search(&kept, &["Wolde"], born).await.unwrap();
}

// Verifies: PTY-018.
#[tokio::test]
async fn the_key_service_opens_no_more_than_the_rate() {
    let world = World::new().await;
    for year in ["1990-01-01", "1991-01-01", "1992-01-01"] {
        world.person("Abe", "Kebede", year).await.unwrap();
    }
    let limited = world.again(
        local(&[1], &world.clock, &world.random, 2),
        Duration::from_secs(2),
    );
    world
        .search(&limited, &["Abe"], Some("1990-01-01"))
        .await
        .unwrap();
    world
        .search(&limited, &["Abe"], Some("1991-01-01"))
        .await
        .unwrap();
    let third = world.search(&limited, &["Abe"], Some("1992-01-01")).await;
    assert!(third.unwrap_err().starts_with("WLT-1305"));
    world
        .clock
        .set(Instant::parse("2026-03-10T09:01:00.000Z").unwrap());
    world
        .search(&limited, &["Abe"], Some("1992-01-01"))
        .await
        .unwrap();
}

// Verifies: PTY-013.
#[tokio::test]
async fn a_new_key_of_the_institution_rewraps_in_steps_and_reads_old_and_new() {
    let world = World::new().await;
    for name in ["Abe", "Bel", "Chu"] {
        world.person(name, "Kebede", "1990-04-02").await.unwrap();
    }
    let both = world.again(
        local(&[1, 2], &world.clock, &world.random, 1000),
        Duration::from_secs(2),
    );
    let step = async || {
        world
            .context()
            .transaction(Cause::operation("party.Rewrap"), async |tx| {
                Ok::<_, DbError>(both.rewrap_keys(tx, 2).await.unwrap())
            })
            .await
            .unwrap()
    };
    assert_eq!(step().await, 2);
    let born = Some("1990-04-02");
    assert_eq!(
        world.search(&both, &["Kebede"], born).await.unwrap().len(),
        3
    );
    assert_eq!(step().await, 1);
    assert_eq!(step().await, 0);
    let new_only = world.again(
        local(&[2], &world.clock, &world.random, 1000),
        Duration::from_secs(2),
    );
    assert_eq!(
        world
            .search(&new_only, &["Kebede"], born)
            .await
            .unwrap()
            .len(),
        3
    );
    let old = "SELECT count(*) FROM party.party WHERE key_version <> 2";
    assert_eq!(world.sql(old), "0");
}
