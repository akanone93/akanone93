// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! An adult who acts for another adult (PTY-120 to PTY-126).

use core::time::Duration;

use kit_contract::testing::Ask;
use kit_contract::{
    Admitted, Approval, Approved, Call, Caller, Channel, Code, Declared, Hash, Module, Principal,
    Session, Strength, Value,
};
use kit_ids::{ApprovalId, CellId, Clock, Instant, PartyId, SessionId, SystemClock, SystemRandom};
use parties::{PartyApi, PartyHelp, PartyState, Settings, op};
use serde_json::json;

use crate::reading::read;
use crate::relations::advance;
use crate::world::{World, admitted, system, write};

/// A person with a session and the approval that is given, if any.
fn by<O: Declared>(party: &str, shown: Option<Strength>) -> Admitted<O> {
    let cell = CellId::parse("cel_01jv000000e00800000000000c").unwrap();
    let digest = Hash::parse(&"1".repeat(64)).unwrap();
    let id = SessionId::new(&SystemClock, &SystemRandom);
    #[allow(
        clippy::disallowed_methods,
        reason = "the test stands for the request layer"
    )]
    let (session, approved) = (
        Session::proven(id, PartyId::parse(party).unwrap(), digest.clone()),
        shown.map(|strength| {
            let act = Code::parse(O::OPERATION.acts.first().unwrap()).unwrap();
            let id = ApprovalId::new(&SystemClock, &SystemRandom);
            Approved::proven(id, strength, act, digest)
        }),
    );
    let who = Principal::person(cell, Channel::App, Caller::Customer, session, approved);
    let until = Instant::parse("2100-01-01T00:00:00.000Z").unwrap();
    let key = kit_ids::UuidText::parse("0192f0c1-0000-7000-8000-000000000001").unwrap();
    Admitted::check(&Call::new(who.unwrap(), until).with_key(key)).unwrap()
}

fn two_staff<O: Declared>(shown: &[Approval]) -> Admitted<O> {
    let ask = Ask::new(O::OPERATION, Caller::Staff).unwrap().showing(shown);
    Admitted::check(&ask.call().unwrap()).unwrap()
}

/// A world that offers helpers for a year, with two identified adults and a child.
async fn family() -> (World, [String; 3]) {
    let settings = Settings {
        helper_max_days: 365,
        ..Settings::default()
    };
    let world = World::with(settings, None, 10_000).await;
    // The database measures the end of a relation by its own clock.
    world.clock.set(SystemClock.now());
    let mut all = Vec::new();
    for (name, born) in [("Abebe", "1950-04-02"), ("Sara", "1980-04-02"), ("Lula", "2012-03-10")] {
        let party = world.person(name, "Bekele", born).await.unwrap();
        world.status(&party, "ACTIVE", "registered").await.unwrap();
        level(&world, &party).await;
        all.push(party);
    }
    (world, all.try_into().unwrap())
}

async fn level(world: &World, party: &str) {
    let body = json!({"partyId": party, "level": "PARTY_LEVEL_LEVEL1", "reasonCode": "checked"});
    write!(world, set_level, system::<op::SetLevel>(), body).unwrap();
}

fn in_days(world: &World, days: i64) -> String {
    let later = world.clock.now().unix_millis() + days * 86_400_000;
    Instant::from_unix_millis(later).unwrap().to_string()
}

fn help(world: &World, helper: &str, owner: &str) -> Value {
    json!({"kind": "PARTY_RELATION_KIND_HELPER_OF", "fromRef": helper, "toRef": owner,
        "rights": ["help.view", "help.pay_named"], "validTo": in_days(world, 90),
        "help": {"most": {"currencyCode": "ETB", "minorUnits": "50000"},
            "payees": ["mer_01jv000000e00800000000000a"]}})
}

async fn right(world: &World, [who, whom]: [&str; 2], right: &str) -> Result<Option<PartyHelp>, String> {
    let body = json!({"partyId": who, "forRef": whom, "right": right});
    read!(world, check_right, system::<op::CheckRight>(), body).map(|answer| answer.help)
}

const PLUS: Option<Strength> = Some(Strength::ApprovePlus);
const ONE: Option<Strength> = Some(Strength::Approve);

// Verifies: PTY-120, PTY-121, PTY-124, PTY-126.
#[tokio::test(flavor = "multi_thread")]
async fn a_helper_has_what_the_owner_has_chosen_until_the_owner_ends_it_with_a_session() {
    let (world, [father, daughter, _]) = family().await;
    let both = [&*daughter, &*father];
    let asked = help(&world, &daughter, &father);
    let weak = write!(world, add_relation, by::<op::AddRelation>(&father, ONE), asked.clone());
    assert!(weak.unwrap_err().contains("ApprovalRequired"));
    let owner = || by::<op::AddRelation>(&father, PLUS);
    let made = write!(world, add_relation, owner(), asked.clone()).unwrap().relation;
    assert_eq!(made.state.code(), "proposed");
    assert!(right(&world, both, "help.view").await.is_err());
    let twice = write!(world, add_relation, owner(), asked).unwrap_err();
    assert!(twice.contains("WLT-1315"), "{twice}");

    // Only the helper accepts; the owner has said yes already.
    let accept = json!({"relationId": made.relation_id.to_string()});
    let own = by::<op::AcceptRelation>(&father, ONE);
    assert!(write!(world, accept_relation, own, accept.clone()).is_err());
    let helper = by::<op::AcceptRelation>(&daughter, ONE);
    write!(world, accept_relation, helper, accept).unwrap();

    let held = right(&world, both, "help.pay_named").await.unwrap().unwrap();
    assert_eq!(held.most.unwrap().minor_units(), 50_000);
    assert_eq!(held.payees.len(), 1);
    right(&world, both, "help.view").await.unwrap();
    // Nothing that was made for a guardian, a company or a looker of another kind.
    for other in ["help.pay", "view", "operate", "approve", "manage", "company.manage"] {
        let refused = right(&world, both, other).await.unwrap_err();
        assert!(refused.contains("WLT-1318"), "{other}: {refused}");
    }
    // The other way round there is nothing at all.
    assert!(right(&world, [&father, &daughter], "help.view").await.is_err());

    let end = json!({"relationId": made.relation_id.to_string(), "reasonCode": "own_wish"});
    write!(world, end_relation, by::<op::EndRelation>(&father, None), end).unwrap();
    assert!(right(&world, both, "help.view").await.is_err());
    let told = world.events.0.lock().unwrap();
    let ended = told.iter().filter(|(_, event)| format!("{event:?}").contains("RelationEnded"));
    assert_eq!(ended.count(), 1);
}

// Verifies: PTY-120, PTY-121.
#[tokio::test(flavor = "multi_thread")]
async fn a_helper_gets_no_right_beyond_the_list_no_open_end_and_no_child() {
    let (world, [father, daughter, child]) = family().await;
    let good = help(&world, &daughter, &father);
    let with = |field: &str, value: Value| {
        let mut asked = good.clone();
        asked.as_object_mut().unwrap().insert(field.to_owned(), value);
        asked
    };
    let units = |units: &str| json!({"most": {"currencyCode": "ETB", "minorUnits": units}});
    let named = json!({"payees": ["mer_01jv000000e00800000000000a"]});
    let many: Vec<_> = (0..21).map(|_| "mer_01jv000000e00800000000000a").collect();
    for (nth, asked) in [
        with("rights", json!(["help.view", "manage"])),
        with("rights", json!(["help.pay_named"])),
        with("rights", json!(["help.view"])),
        with("rights", json!([])),
        with("help", json!(null)),
        with("help", units("100")),
        with("help", units("0")),
        with("help", named),
        with("help", json!({"most": {"currencyCode": "ETB", "minorUnits": "1"}, "payees": many})),
        with("validTo", json!(null)),
        with("validTo", json!(in_days(&world, 366))),
        with("validTo", json!(in_days(&world, -1))),
        with("fromRef", json!(child)),
        with("fromRef", json!(father)),
        with("toRef", json!(daughter)),
    ]
    .into_iter()
    .enumerate()
    {
        let owner = by::<op::AddRelation>(&father, PLUS);
        assert!(write!(world, add_relation, owner, asked).is_err(), "{nth}");
    }
    // A child names no helper, a helper does not name itself, and no module or company does.
    let mut of_child = good.clone();
    of_child.as_object_mut().unwrap().insert("toRef".to_owned(), json!(child));
    assert!(write!(world, add_relation, by::<op::AddRelation>(&child, PLUS), of_child).is_err());
    let helper = by::<op::AddRelation>(&daughter, PLUS);
    assert!(write!(world, add_relation, helper, good.clone()).is_err());
    for module in [Module::Identity, Module::Onboarding, Module::Wallets] {
        let who = admitted::<op::AddRelation>(Caller::System, module, None).unwrap();
        assert!(write!(world, add_relation, who, good.clone()).is_err());
    }
    // Another kind has neither the rights nor the terms of a helper.
    let other = json!({"kind": "PARTY_RELATION_KIND_TRUSTED_PERSON_OF", "fromRef": daughter,
        "toRef": father, "rights": ["help.view"]});
    assert!(write!(world, add_relation, by::<op::AddRelation>(&father, PLUS), other).is_err());
    assert_eq!(world.sql("SELECT count(*) FROM party.relation"), "0");
}

// Verifies: PTY-120.
#[tokio::test(flavor = "multi_thread")]
async fn without_the_setting_nobody_gets_a_helper() {
    let world = World::new().await;
    let one = world.person("Abebe", "Bekele", "1950-04-02").await.unwrap();
    let two = world.person("Sara", "Bekele", "1980-04-02").await.unwrap();
    for party in [&one, &two] {
        world.status(party, "ACTIVE", "registered").await.unwrap();
        level(&world, party).await;
    }
    let asked = help(&world, &two, &one);
    let refused = write!(world, add_relation, by::<op::AddRelation>(&one, PLUS), asked);
    assert!(refused.unwrap_err().contains("FeatureDisabled"));
}

// Verifies: PTY-122.
#[tokio::test(flavor = "multi_thread")]
async fn a_document_of_a_court_needs_two_of_the_staff_and_its_own_end() {
    let (world, [father, daughter, _]) = family().await;
    let both = [&*daughter, &*father];
    let mut asked = help(&world, &daughter, &father);
    let fields = asked.as_object_mut().unwrap();
    fields.insert("reasonCode".to_owned(), json!("court"));
    fields.insert("validTo".to_owned(), json!(in_days(&world, 900)));
    let pair = [Approval::FourEyes, Approval::Reason];
    let alone = [Approval::Permission, Approval::Reason];
    let bare = write!(world, add_relation, two_staff::<op::AddRelation>(&pair), asked.clone());
    assert!(bare.unwrap_err().contains("WLT-1319"));
    let fields = asked.as_object_mut().unwrap();
    fields.insert("evidence".to_owned(), json!(["court-1"]));
    let one = write!(world, add_relation, two_staff::<op::AddRelation>(&alone), asked.clone());
    assert!(one.is_err());
    let who = two_staff::<op::AddRelation>(&pair);
    let made = write!(world, add_relation, who, asked).unwrap().relation;
    assert_eq!(made.state.code(), "active");
    right(&world, both, "help.pay_named").await.unwrap();

    // The end of the document is the end, without anybody asking.
    advance(&world, Duration::from_hours(24 * 901));
    assert!(right(&world, both, "help.view").await.is_err());
}

// Verifies: PTY-126.
#[tokio::test(flavor = "multi_thread")]
async fn a_restriction_of_either_side_takes_every_right_and_the_database_keeps_the_terms() {
    let (world, [father, daughter, _]) = family().await;
    let both = [&*daughter, &*father];
    let asked = help(&world, &daughter, &father);
    let owner = by::<op::AddRelation>(&father, PLUS);
    let made = write!(world, add_relation, owner, asked).unwrap().relation;
    let accept = json!({"relationId": made.relation_id.to_string()});
    write!(world, accept_relation, by::<op::AcceptRelation>(&daughter, ONE), accept).unwrap();
    for change in [
        "help_most = help_most * 2",
        "valid_to = valid_to + interval '1 day'",
        "help_payees = help_payees || '{pty_01jv000000e00800000000000a}'",
        "rights = '{help.view,help.pay}'",
        "help_currency = NULL, help_most = NULL",
    ] {
        let aside = "ALTER TABLE party.relation DISABLE TRIGGER kit_z_cause, \
                     DISABLE TRIGGER kit_changed, DISABLE TRIGGER kit_removed";
        let set = format!("UPDATE party.relation SET {change}");
        let wrong = world.db.psql("postgres", &[aside, &set]).unwrap_err();
        let own = ["never change", "no such way", "relation_helper"];
        assert!(own.iter().any(|one| wrong.contains(one)), "{change}: {wrong}");
    }
    for party in [&father, &daughter] {
        right(&world, both, "help.view").await.unwrap();
        world.status(party, "RESTRICTED", "risk_case").await.unwrap();
        assert!(right(&world, both, "help.view").await.is_err(), "{party}");
        assert_eq!(world.status(party, "ACTIVE", "cleared").await.unwrap(), PartyState::Active.code());
    }
}
