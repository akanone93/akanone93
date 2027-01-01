// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Relations, rights and nominees.

use core::time::Duration;

use kit_contract::{Admitted, Caller, Module, Value};
use kit_ids::{Clock, Instant, SystemClock};
use parties::{PartyApi, PartyEvent, op};

use crate::reading::{json, read, with_phone};
use crate::world::{World, admitted, system, write};

pub(crate) fn advance(world: &World, by: Duration) {
    let now = world.clock.now().unix_millis();
    let later = now + i64::try_from(by.as_millis()).unwrap();
    world.clock.set(Instant::from_unix_millis(later).unwrap());
}

/// Two active parties.
async fn pair(world: &World) -> (String, String) {
    let one = world.person("Abebe", "Bekele", "1990-04-02").await.unwrap();
    let two = world.person("Kebede", "Alemu", "2009-03-10").await.unwrap();
    for party in [&one, &two] {
        world.status(party, "ACTIVE", "registered").await.unwrap();
    }
    (one, two)
}

fn relation(kind: &str, from: &str, to: &str, rest: &str) -> Value {
    json(&format!(
        r#"{{"kind":"PARTY_RELATION_KIND_{kind}","fromRef":"{from}","toRef":"{to}"{rest}}}"#
    ))
}

fn of(module: Module) -> Admitted<op::AddRelation> {
    admitted(Caller::System, module, None).unwrap()
}

async fn right(world: &World, party: &str, whom: &str, right: &str) -> Result<(), String> {
    let body = json(&format!(
        r#"{{"partyId":"{party}","forRef":"{whom}","right":"{right}"}}"#
    ));
    read!(world, check_right, system::<op::CheckRight>(), body).map(|_| ())
}

const PROVEN: &str = r#","rights":["approve"],"evidence":["letter-1"]"#;

// Verifies: PTY-060, PTY-061, PTY-062. Example: PTY-061/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_right_ends_with_its_relation_and_with_an_expiry() {
    let world = World::new().await;
    let (one, two) = pair(&world).await;
    let shop = "agt_01jv000000e00800000000000a";
    assert!(
        right(&world, &one, &two, "approve")
            .await
            .unwrap_err()
            .contains("WLT-1318")
    );
    let body = relation("CASHIER_OF", &one, shop, PROVEN);
    let added = write!(world, add_relation, of(Module::Merchants), body).unwrap();
    right(&world, &one, shop, "approve").await.unwrap();
    assert!(right(&world, &one, shop, "manage").await.is_err());
    let id = added.relation.relation_id;
    let end = json(&format!(r#"{{"relationId":"{id}","reasonCode":"left"}}"#));
    let who = admitted::<op::EndRelation>(Caller::System, Module::Merchants, None).unwrap();
    write!(world, end_relation, who, end).unwrap();
    assert!(
        right(&world, &one, shop, "approve")
            .await
            .unwrap_err()
            .contains("WLT-1318")
    );
    let last = format!("{:?}", world.events.0.lock().unwrap().last().unwrap().1);
    assert!(last.contains("RelationEnded"), "{last}");
    // The database looks at its own clock too, so the end lies after the day of the test.
    let month = Duration::from_hours(30 * 24);
    let later = |from: Instant| {
        let by = i64::try_from(month.as_millis()).unwrap();
        Instant::from_unix_millis(from.unix_millis() + by).unwrap()
    };
    let end = later(SystemClock.now());
    let until = format!(r#","rights":["approve"],"evidence":["mandate"],"validTo":"{end}""#);
    let body = relation("DIRECTOR_OF", &one, &two, &until);
    write!(world, add_relation, of(Module::Business), body).unwrap();
    right(&world, &one, &two, "approve").await.unwrap();
    world.clock.set(later(end));
    assert!(right(&world, &one, &two, "approve").await.is_err());
}

// Verifies: PTY-063, PTY-064.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_gives_himself_a_right() {
    let world = World::new().await;
    let (one, two) = pair(&world).await;
    let mine = with_phone(&world, "Sara", "+251911000021").await;
    let customer =
        || admitted::<op::AddRelation>(Caller::Customer, Module::Identity, None).unwrap();
    // The customer of the samples is neither: it can give nobody's rights away.
    for (from, to) in [(&one, &two), (&mine, &one)] {
        let body = relation("JOINT_HOLDER_OF", from, to, PROVEN);
        let refused = write!(world, add_relation, customer(), body).unwrap_err();
        assert!(refused.contains("WLT-1318"), "{refused}");
    }
    let own = customer().principal().party().unwrap().to_string();
    let body = relation("ASSISTANT_OF", &own, &one, PROVEN);
    let refused = write!(world, add_relation, customer(), body).unwrap_err();
    assert!(refused.contains("WLT-1315"), "{refused}");
    let body = relation("OWNER_OF", &one, &one, PROVEN);
    let refused = write!(world, add_relation, of(Module::Business), body).unwrap_err();
    assert!(refused.contains("WLT-1315"), "{refused}");
    // Without evidence or acceptance the relation stays proposed and gives nothing.
    for (kind, module, rest) in [
        ("JOINT_HOLDER_OF", Module::Wallets, PROVEN),
        ("DIRECTOR_OF", Module::Business, r#","rights":["approve"]"#),
    ] {
        let body = relation(kind, &one, &two, rest);
        let added = write!(world, add_relation, of(module), body).unwrap();
        assert_eq!(added.relation.state.code(), "proposed", "{kind}");
        let id = added.relation.relation_id;
        let accept = json(&format!(r#"{{"relationId":"{id}"}}"#));
        let who = admitted::<op::AcceptRelation>(Caller::System, module, None).unwrap();
        assert!(
            write!(world, accept_relation, who, accept).is_err(),
            "{kind}"
        );
        assert!(right(&world, &one, &two, "approve").await.is_err());
    }
    let body = relation("OWNER_OF", &one, &two, PROVEN);
    write!(world, add_relation, of(Module::Business), body.clone()).unwrap();
    let again = write!(world, add_relation, of(Module::Business), body);
    assert!(again.unwrap_err().contains("WLT-1315"));
    let cycle = relation("OWNER_OF", &two, &one, PROVEN);
    let refused = write!(world, add_relation, of(Module::Business), cycle);
    assert!(refused.unwrap_err().contains("WLT-1315"));
    let other = relation("CASHIER_OF", &two, &one, PROVEN);
    let refused = write!(world, add_relation, of(Module::Insights), other);
    assert!(refused.unwrap_err().contains("WLT-1303"));
    let forced = crate::reading::as_module(&world, "UPDATE party.relation SET state = 'active'");
    assert!(forced.unwrap_err().contains("permission denied"));
}

// Verifies: PTY-065. Example: PTY-065/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_guardianship_ends_on_the_birthday_of_majority() {
    let world = World::new().await;
    let (one, ward) = pair(&world).await;
    let body = relation("GUARDIAN_OF", &one, &ward, PROVEN);
    let added = write!(world, add_relation, of(Module::Onboarding), body).unwrap();
    let end = Instant::parse("2027-03-10T00:00:00.000Z").unwrap();
    assert_eq!(added.relation.valid_to, Some(end));
    let notices = || {
        let events = world.events.0.lock().unwrap();
        let of_notice =
            |e: &&(String, PartyEvent)| matches!(e.1, PartyEvent::GuardianshipEnding(_));
        events.iter().filter(of_notice).count()
    };
    let day = Duration::from_hours(24);
    advance(&world, day * 335);
    world.parties.upkeep(&mut world.context()).await.unwrap();
    world.parties.upkeep(&mut world.context()).await.unwrap();
    assert_eq!(notices(), 1);
    right(&world, &one, &ward, "approve").await.unwrap();
    advance(&world, day * 31);
    assert!(right(&world, &one, &ward, "approve").await.is_err());
    world.parties.upkeep(&mut world.context()).await.unwrap();
    let state = world.sql("SELECT state || ' ' || end_reason FROM party.relation");
    assert_eq!(state, "ended majority");
}

// Verifies: PTY-090, PTY-091, PTY-092. Example: PTY-091/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_nominee_only_reports_and_a_confirmed_death_ends_the_rights() {
    let world = World::new().await;
    let (dead, _) = pair(&world).await;
    let customer =
        || admitted::<op::ReportDeath>(Caller::Customer, Module::Identity, None).unwrap();
    let nominee = customer().principal().party().unwrap().to_string();
    let report = json(&format!(
        r#"{{"partyId":"{dead}","documentRefs":["certificate"]}}"#
    ));
    let refused = write!(world, report_death, customer(), report.clone());
    assert!(refused.unwrap_err().contains("WLT-1318"));
    // The nominee of the samples becomes a party of this database.
    let made = world.person("Hana", "Tesfaye", "1980-01-01").await.unwrap();
    world.status(&made, "ACTIVE", "registered").await.unwrap();
    let body = relation("ASSISTANT_OF", &made, &dead, PROVEN);
    write!(world, add_relation, of(Module::Agents), body).unwrap();
    right(&world, &made, &dead, "approve").await.unwrap();
    assert_ne!(made, nominee);
    let staff = admitted::<op::ReportDeath>(Caller::Staff, Module::Support, None).unwrap();
    write!(world, report_death, staff, report).unwrap();
    assert!(right(&world, &made, &dead, "approve").await.is_err());
    let left = "SELECT count(*) FROM party.relation WHERE state <> 'ended'";
    assert_eq!(world.sql(left), "0");
}

// Verifies: PTY-060.
#[tokio::test(flavor = "multi_thread")]
async fn a_ward_does_not_end_its_guardianship() {
    let world = World::new().await;
    let (one, _) = pair(&world).await;
    let mine = admitted::<op::EndRelation>(Caller::Customer, Module::Identity, None).unwrap();
    let ward = mine.principal().party().unwrap().to_string();
    let made = world.person("Lula", "Alemu", "2012-03-10").await.unwrap();
    let body = relation("GUARDIAN_OF", &one, &made, PROVEN);
    let added = write!(world, add_relation, of(Module::Onboarding), body).unwrap();
    let id = added.relation.relation_id;
    let end = json(&format!(r#"{{"relationId":"{id}","reasonCode":"mine"}}"#));
    let refused = write!(world, end_relation, mine, end).unwrap_err();
    assert!(refused.contains("WLT-1300") && ward != made, "{refused}");
}
