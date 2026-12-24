// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Organisations, nominees and identity documents.

use core::time::Duration;

use kit_contract::{Admitted, Caller, Module, Value};
use parties::{PartyApi, PartyEvent, op};

use crate::reading::json;
use crate::relations::advance;
use crate::world::{World, admitted, system, write};

async fn company(world: &World, name: &str) -> String {
    let body = json(&format!(
        r#"{{"kind":"PARTY_KIND_ORGANISATION","organisation":{{"legalName":"{name}"}}}}"#
    ));
    let made = write!(world, create, system::<op::Create>(), body).unwrap();
    made.party_id.to_string()
}

fn holdings(organisation: &str, owners: &[(&str, i64, &str)]) -> Value {
    let owners: Vec<String> = owners
        .iter()
        .map(|(holder, share, control)| {
            format!(
                r#"{{"personId":"{holder}","share":{{"value":{share}}},
                "control":"PARTY_CONTROL_{control}","evidence":["register"]}}"#
            )
        })
        .collect();
    let owners = owners.join(",");
    json(&format!(
        r#"{{"organisationId":"{organisation}","owners":[{owners}]}}"#
    ))
}

fn business() -> Admitted<op::SetOwnership> {
    admitted(Caller::System, Module::Business, None).unwrap()
}

// Verifies: PTY-070. Example: PTY-070/a.
#[tokio::test(flavor = "multi_thread")]
async fn indirect_shares_are_added_and_a_cycle_is_refused() {
    let world = World::new().await;
    let person = world.person("Abebe", "Bekele", "1990-04-02").await.unwrap();
    let small = world.person("Kebede", "Alemu", "1991-04-02").await.unwrap();
    let (top, middle) = (
        company(&world, "Top").await,
        company(&world, "Middle").await,
    );
    let nobody = holdings(&top, &[(&small, 100_000, "SHARE")]);
    let refused = write!(world, set_ownership, business(), nobody).unwrap_err();
    assert!(refused.contains("WLT-1301"), "{refused}");
    assert_eq!(world.sql("SELECT count(*) FROM party.holding"), "0");
    let inner = holdings(&middle, &[(&person, 500_000, "SHARE")]);
    write!(world, set_ownership, business(), inner).unwrap();
    let outer = holdings(
        &top,
        &[(&middle, 600_000, "SHARE"), (&small, 100_000, "SHARE")],
    );
    let owners = write!(world, set_ownership, business(), outer)
        .unwrap()
        .beneficial_owners;
    assert_eq!(owners.len(), 1);
    assert_eq!(owners[0].person_id.to_string(), person);
    assert_eq!(owners[0].share.parts(), 300_000);
    assert_eq!(owners[0].path.len(), 1);
    let cycle = holdings(
        &middle,
        &[(&top, 500_000, "SHARE"), (&person, 1, "SENIOR_MANAGER")],
    );
    let refused = write!(world, set_ownership, business(), cycle);
    assert!(refused.is_err());
    let too_much = holdings(
        &top,
        &[(&person, 600_000, "SHARE"), (&small, 600_000, "SHARE")],
    );
    assert!(write!(world, set_ownership, business(), too_much).is_err());
}

// Verifies: PTY-071.
#[tokio::test(flavor = "multi_thread")]
async fn a_representative_without_evidence_has_no_right() {
    let world = World::new().await;
    let person = world.person("Abebe", "Bekele", "1990-04-02").await.unwrap();
    let firm = company(&world, "Firm").await;
    for party in [&person, &firm] {
        world.status(party, "ACTIVE", "registered").await.unwrap();
    }
    let body = json(&format!(
        r#"{{"kind":"PARTY_RELATION_KIND_DIRECTOR_OF","fromRef":"{person}","toRef":"{firm}",
        "rights":["view"]}}"#
    ));
    let who = admitted::<op::AddRelation>(Caller::System, Module::Business, None).unwrap();
    write!(world, add_relation, who, body).unwrap();
    let ask = json(&format!(
        r#"{{"partyId":"{person}","forRef":"{firm}","right":"view"}}"#
    ));
    let refused = world
        .parties
        .check_right(
            &mut world.context(),
            &system::<op::CheckRight>(),
            crate::world::request(ask),
        )
        .await;
    assert!(
        crate::world::told(refused)
            .unwrap_err()
            .contains("WLT-1318")
    );
}

// Verifies: PTY-073.
#[tokio::test(flavor = "multi_thread")]
async fn a_document_tells_once_that_it_expires_and_once_that_it_was_not_replaced() {
    let world = World::new().await;
    let party = world.person("Abebe", "Bekele", "1990-04-02").await.unwrap();
    let document = |expires: &str| {
        json(&format!(
            r#"{{"partyId":"{party}","document":{{"type":"passport","number":"X123456",
            "issuingCountry":"ET","expiresOn":"{expires}",
            "source":"PARTY_DOCUMENT_SOURCE_STAFF"}}}}"#
        ))
    };
    let refused = write!(
        world,
        add_document,
        system::<op::AddDocument>(),
        document("2020-01-01")
    );
    assert!(refused.unwrap_err().contains("WLT-1301"));
    write!(
        world,
        add_document,
        system::<op::AddDocument>(),
        document("2026-05-01")
    )
    .unwrap();
    let count = |expiring: bool| {
        let events = world.events.0.lock().unwrap();
        let of = |e: &&(String, PartyEvent)| match e.1 {
            PartyEvent::DocumentExpiring(_) => expiring,
            PartyEvent::DocumentExpired(_) => !expiring,
            _ => false,
        };
        events.iter().filter(of).count()
    };
    let day = Duration::from_hours(24);
    for (wait, expiring, expired) in [(25, 1, 0), (1, 1, 0), (30, 1, 0), (30, 1, 1), (1, 1, 1)] {
        advance(&world, day * wait);
        world.parties.upkeep(&mut world.context()).await.unwrap();
        assert_eq!(
            (count(true), count(false)),
            (expiring, expired),
            "after {wait}"
        );
    }
    let stored = "SELECT state FROM party.document";
    assert_eq!(world.sql(stored), "expired");
    world.status(&party, "ACTIVE", "registered").await.unwrap();
    write!(
        world,
        add_document,
        system::<op::AddDocument>(),
        document("2030-01-01")
    )
    .unwrap();
    let states = "SELECT string_agg(state, ' ' ORDER BY state) FROM party.document";
    assert_eq!(world.sql(states), "replaced valid");
}

// Verifies: PTY-064.
#[tokio::test(flavor = "multi_thread")]
async fn nominees_never_share_more_than_the_whole() {
    let world = World::new().await;
    let owner = world.person("Abebe", "Bekele", "1990-04-02").await.unwrap();
    let mut ids = Vec::new();
    for given in ["Kebede", "Sara"] {
        let nominee = world.person(given, "Alemu", "1991-04-02").await.unwrap();
        let body = json(&format!(
            r#"{{"kind":"PARTY_RELATION_KIND_NOMINEE_OF","fromRef":"{nominee}","toRef":"{owner}"}}"#
        ));
        let who = admitted::<op::AddRelation>(Caller::System, Module::Wallets, None).unwrap();
        ids.push(
            write!(world, add_relation, who, body)
                .unwrap()
                .relation
                .relation_id,
        );
    }
    let put = async |id: &kit_ids::RelationId, order: u8, share: u32| {
        let body = json(&format!(
            r#"{{"relationId":"{id}","order":{order},"share":{{"value":{share}}}}}"#
        ));
        let who = admitted::<op::PutNominee>(Caller::System, Module::Wallets, None).unwrap();
        write!(world, put_nominee, who, body)
    };
    put(&ids[0], 1, 600_000).await.unwrap();
    assert!(
        put(&ids[1], 2, 500_000)
            .await
            .unwrap_err()
            .contains("WLT-1301")
    );
    assert!(
        put(&ids[1], 1, 400_000)
            .await
            .unwrap_err()
            .contains("WLT-1301")
    );
    put(&ids[1], 2, 400_000).await.unwrap();
}
