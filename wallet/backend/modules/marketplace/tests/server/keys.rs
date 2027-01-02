// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Partner keys and signed calls, and the closure of a customer.

use kit_contract::shared::closure::{self, ClosureParticipant};
use kit_contract::testing::{OTHER_PERSON, PERSON, admitted};
use kit_contract::{Caller, Hash};
use kit_ids::{CaseId, Instant, PartyId};
use marketplace::PartnerCall;

use crate::world::{World, id};

fn key(fill: char) -> String {
    format!(
        "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE{}==",
        fill.to_string().repeat(86)
    )
}

fn add(person: &str, public: &str) -> String {
    let partner = id("ptn", "0a");
    format!("SELECT market.add_key('{partner}', 'live', '{public}', '{person}')")
}

// Verifies: MKT-120, MKT-121.
#[tokio::test(flavor = "multi_thread")]
async fn a_key_needs_two_persons_and_only_a_public_part_comes_in() {
    let world = World::new().await;
    world.seed("market.partner_key", "DELETE FROM market.partner_key");
    let said = |statement: String| world.as_module(&statement).unwrap();
    // A private key, or anything else that is not a public P-256 key.
    let private = "MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg".repeat(2);
    assert!(said(add(PERSON, &private)).contains("BAD"));
    assert!(said(add(PERSON, &key('A'))).contains("PROPOSED"));
    assert!(
        said(add(PERSON, &key('A'))).contains("PROPOSED"),
        "one person"
    );
    assert!(said(add(OTHER_PERSON, &key('A'))).contains("ADDED"));
    assert!(said(add(OTHER_PERSON, &key('A'))).contains("TAKEN"));
    said(add(PERSON, &key('B')));
    said(add(OTHER_PERSON, &key('B')));
    assert!(
        said(add(PERSON, &key('C'))).contains("FULL"),
        "two at a time"
    );
    let by_hand = world.as_module(&format!(
        "INSERT INTO market.partner_key (fingerprint, partner_id, environment)
         VALUES (repeat('e', 64), '{}', 'live')",
        id("ptn", "0a")
    ));
    assert!(by_hand.unwrap_err().contains("42501"));
}

// Verifies: MKT-121, SCR-004.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_is_taken_once_in_time_and_only_under_a_living_key() {
    let world = World::new().await;
    world.seed("market.partner_key", "DELETE FROM market.partner_key");
    for person in [PERSON, OTHER_PERSON] {
        world.as_module(&add(person, &key('A'))).unwrap();
    }
    let print = world.one("SELECT fingerprint FROM market.partner_key");
    let now = world.one(
        "SELECT to_char(transaction_timestamp() AT TIME ZONE 'UTC',
            'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"')",
    );
    let call = PartnerCall {
        fingerprint: Hash::parse(&print).unwrap(),
        signed_at: Instant::parse(&now).unwrap(),
        key: "k-1".to_owned(),
        address: "https://partners.example".to_owned(),
        body: Hash::parse(&"a".repeat(64)).unwrap(),
        signature: b"good".to_vec(),
    };
    let mut context = world.context();
    let module = &world.module;
    let taken = module.partner_call(&mut context, &call).await.unwrap();
    assert_eq!(taken.to_string(), id("ptn", "0a"));
    let refused = [
        call.clone(),
        PartnerCall {
            key: "k-2".to_owned(),
            signature: b"bad".to_vec(),
            ..call.clone()
        },
        PartnerCall {
            key: "k-3".to_owned(),
            address: "https://elsewhere.example".to_owned(),
            ..call.clone()
        },
        PartnerCall {
            key: "k-4".to_owned(),
            signed_at: Instant::parse("2020-01-01T00:00:00.000Z").unwrap(),
            ..call.clone()
        },
    ];
    for call in refused {
        assert!(
            module.partner_call(&mut context, &call).await.is_err(),
            "{}",
            call.key
        );
    }
    world.others.said().signature = None;
    let unknown = PartnerCall {
        key: "k-5".to_owned(),
        ..call.clone()
    };
    assert!(module.partner_call(&mut context, &unknown).await.is_err());
    world.others.said().signature = Some(b"good".to_vec());
    module.partner_call(&mut context, &unknown).await.unwrap();
    world.seed(
        "market.partner_key",
        "UPDATE market.partner_key SET ended_at = transaction_timestamp()",
    );
    let after = PartnerCall {
        key: "k-6".to_owned(),
        ..call
    };
    assert!(module.partner_call(&mut context, &after).await.is_err());
}

// Verifies: MKT-015, MKT-120, MKT-121. A test key takes no call, and one person adds no key.
#[tokio::test(flavor = "multi_thread")]
async fn a_test_key_takes_no_live_call_and_nobody_is_not_a_second_person() {
    let world = World::new().await;
    world.seed("market.partner_key", "DELETE FROM market.partner_key");
    world.as_module(&add(PERSON, &key('A'))).unwrap();
    let partner = id("ptn", "0a");
    let nobody = world.as_module(&format!(
        "SELECT market.add_key('{partner}', 'live', '{}', NULL)",
        key('A')
    ));
    assert!(nobody.unwrap_err().contains("a value is missing"));
    assert_eq!(world.one("SELECT count(*) FROM market.partner_key"), "0");
    for person in [PERSON, OTHER_PERSON] {
        let added = add(person, &key('B')).replace("'live'", "'test'");
        world.as_module(&added).unwrap();
    }
    let print = world.one("SELECT fingerprint FROM market.partner_key");
    let taken = world
        .as_module(&format!(
            "SELECT coalesce(market.take_call('{print}', transaction_timestamp(), 'k', 300),
                'refused')"
        ))
        .unwrap();
    assert!(taken.lines().any(|line| line == "refused"), "{taken}");
    let call = call_of(&world, &print);
    let mut context = world.context();
    let done = world.module.partner_call(&mut context, &call).await;
    assert!(done.is_err());
    // A time far ahead is refused like a time long past.
    world.seed(
        "market.partner_key",
        "UPDATE market.partner_key SET environment = 'live'",
    );
    let ahead = PartnerCall {
        signed_at: Instant::parse("2090-01-01T00:00:00.000Z").unwrap(),
        ..call.clone()
    };
    assert!(
        world
            .module
            .partner_call(&mut context, &ahead)
            .await
            .is_err()
    );
    world
        .module
        .partner_call(&mut context, &call)
        .await
        .unwrap();
}

/// A call signed now under this key.
fn call_of(world: &World, print: &str) -> PartnerCall {
    let now = world.one(
        "SELECT to_char(transaction_timestamp() AT TIME ZONE 'UTC',
            'YYYY-MM-DD\"T\"HH24:MI:SS.MS\"Z\"')",
    );
    PartnerCall {
        fingerprint: Hash::parse(print).unwrap(),
        signed_at: Instant::parse(&now).unwrap(),
        key: "k-1".to_owned(),
        address: "https://partners.example".to_owned(),
        body: Hash::parse(&"a".repeat(64)).unwrap(),
        signature: b"good".to_vec(),
    }
}

// Verifies: MKT-122.
#[tokio::test(flavor = "multi_thread")]
async fn a_closure_lists_what_is_left_and_ends_mandates_and_points() {
    let world = World::new().await;
    world.lot("0a", 500, "1 year");
    world.seed("market.mandate", &mandate_row());
    let mut context = world.context();
    let party = PartyId::parse(PERSON).unwrap();
    let ask = admitted::<closure::op::ListObligations>(Caller::System).unwrap();
    let asked = closure::ListObligationsRequest { party_id: party };
    let listed = world
        .module
        .list_obligations(&mut context, &ask, asked.clone());
    assert_eq!(listed.await.unwrap().obligations.len(), 2);
    let ask_close = admitted::<closure::op::Close>(Caller::System).unwrap();
    let close = closure::CloseRequest {
        party_id: party,
        closure_id: CaseId::parse(&id("cas", "0a")).unwrap(),
    };
    for _ in 0..2 {
        let done = world.module.close(&mut context, &ask_close, close.clone());
        done.await.unwrap();
    }
    assert_eq!(
        world.one("SELECT sum(remaining) FROM market.points_lot"),
        "0"
    );
    assert_eq!(world.one("SELECT state FROM market.mandate"), "ended");
    assert_eq!(world.others.said().mandates_ended.len(), 1);
    let listed = world.module.list_obligations(&mut context, &ask, asked);
    assert_eq!(listed.await.unwrap().obligations, []);
}

pub(crate) fn mandate_row() -> String {
    format!(
        "INSERT INTO market.mandate (id, partner_id, party_id, mini_app_id, state, currency,
             max_per_charge, max_per_period, period, valid_to, approval_ref, cause_id)
         VALUES ('{}', '{}', '{PERSON}', '{}', 'active', 'XAF', 100, 100, 'month',
             '2099-01-01', 'apr.1', gen_random_uuid())",
        id("mnd", "0a"),
        id("ptn", "0a"),
        id("mna", "0a")
    )
}
