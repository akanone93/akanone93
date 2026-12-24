// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `reach.CheckUssdAccess` on the real database, and the suite for it.

use core::future::{Future, ready};
use std::sync::Arc;

use kit_contract::suite::{Bench, request, run};
use kit_contract::testing::admitted;
use kit_contract::{Body, Call, Caller, Door, Halted, Operation, enter, leave, unknown_operation};
use kit_errors::GeneralError;
use kit_errors::codes::reach::Reach;
use reach::{
    CASES, Configuration, OPERATIONS, ReachApi, ReachError, ReachModule, UssdSettings, op,
};

use crate::world::World;

const PERSON: &str = "01900000-0000-7000-8000-000000000001";

struct Fixed(Option<UssdSettings>);

impl Configuration for Fixed {
    fn ussd(&self) -> Option<UssdSettings> {
        self.0
    }
}

fn settings() -> UssdSettings {
    UssdSettings {
        channel_allowed: true,
        enabled: true,
        opt_in_required: false,
        session_limit_seconds: 120,
    }
}

fn module(settings: Option<UssdSettings>) -> ReachModule {
    ReachModule::new(Arc::new(Fixed(settings)))
}

/// Writes as the role of the module.
fn as_module(world: &World, statement: &str) -> Result<String, String> {
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'reach.SetPreferences', \
                 '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    let role = "SET LOCAL ROLE reach_write";
    world
        .db
        .psql("postgres", &["BEGIN", cause, role, statement, "COMMIT"])
}

/// The row of the person of the samples.
fn choose(world: &World, choice: &str) {
    let party: kit_ids::PartyId = "pty_01jv000000e00800000000000a".parse().unwrap();
    let id = kit_db::IdempotencyKey::of_row(kit_db::RowId::new(party.to_bytes())).to_string();
    let statement = format!(
        "INSERT INTO reach.preference (party_id, ussd) VALUES ('{id}', {choice}) \
         ON CONFLICT (party_id) DO UPDATE SET ussd = excluded.ussd"
    );
    as_module(world, &statement).unwrap();
}

async fn ask(world: &World, settings: Option<UssdSettings>) -> Result<u32, String> {
    let request = request::<op::CheckUssdAccess>(CASES, "ussd is allowed").unwrap();
    let allowed = admitted::<op::CheckUssdAccess>(Caller::System).unwrap();
    let answer = module(settings)
        .check_ussd_access(&mut world.context(), &allowed, request)
        .await;
    match answer {
        Ok(answer) => Ok(answer.session_limit_seconds),
        Err(refusal) => Err(format!("{refusal:?}")),
    }
}

// Verifies: RCH-064.
// Example: RCH-064/a.
#[tokio::test]
async fn ussd_is_refused_unless_country_institution_and_customer_allow_it() {
    let world = World::new().await;
    let not_enabled = format!(
        "{:?}",
        kit_contract::Refusal::from(ReachError::UssdNotEnabled)
    );
    let opt_in = UssdSettings {
        opt_in_required: true,
        ..settings()
    };
    let forbidden = UssdSettings {
        channel_allowed: false,
        ..settings()
    };
    let off = UssdSettings {
        enabled: false,
        ..settings()
    };
    // No choice yet.
    assert_eq!(ask(&world, Some(settings())).await, Ok(120));
    for refused in [None, Some(opt_in), Some(forbidden), Some(off)] {
        assert_eq!(ask(&world, refused).await, Err(not_enabled.clone()));
    }
    choose(&world, "'on'");
    assert_eq!(ask(&world, Some(opt_in)).await, Ok(120));
    for refused in [None, Some(forbidden), Some(off)] {
        assert_eq!(ask(&world, refused).await, Err(not_enabled.clone()));
    }
    choose(&world, "'off'");
    assert_eq!(
        ask(&world, Some(settings())).await,
        Err(not_enabled.clone())
    );
    choose(&world, "NULL");
    assert_eq!(ask(&world, Some(opt_in)).await, Err(not_enabled));
    // A limit outside its bounds opens nothing.
    for seconds in [0, 29, 181] {
        let wrong = UssdSettings {
            session_limit_seconds: seconds,
            ..settings()
        };
        let stopped = format!(
            "{:?}",
            kit_contract::Refusal::<ReachError>::from(GeneralError::StoppedForSafety)
        );
        assert_eq!(ask(&world, Some(wrong)).await, Err(stopped));
    }
}

// Verifies: RCH-064. The database keeps no other word, and nobody forgets a choice.
#[tokio::test]
async fn the_database_keeps_only_a_clear_choice() {
    let world = World::new().await;
    let insert = |choice: &str| {
        let statement = format!(
            "INSERT INTO reach.preference (party_id, ussd) VALUES ('{PERSON}', '{choice}')"
        );
        as_module(&world, &statement)
    };
    for choice in ["yes", "", "ON"] {
        assert!(insert(choice).is_err(), "{choice:?}");
    }
    insert("on").unwrap();
    assert!(insert("off").is_err(), "one row for a person");
    assert!(as_module(&world, "DELETE FROM reach.preference").is_err());
}

struct Real(World, ReachModule);

fn own() -> &'static [Operation] {
    let at = OPERATIONS.iter().position(|o| o.name == "CheckUssdAccess");
    &OPERATIONS[at.unwrap()..=at.unwrap()]
}

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        own()
    }

    async fn call(&self, call: &Call, name: &str, request: Body) -> Result<Body, Halted> {
        if name != "CheckUssdAccess" {
            return Err(unknown_operation());
        }
        let (admitted, request) = enter::<op::CheckUssdAccess>(call, request)?;
        let answer = self
            .1
            .check_ussd_access(&mut self.0.context(), &admitted, request)
            .await?;
        Ok(leave(&answer))
    }
}

struct Stage;

impl Bench for Stage {
    type Door = Real;

    async fn stage(&self, given: &str) -> Real {
        let allowed = given != "ussd is not enabled";
        let settings = UssdSettings {
            channel_allowed: allowed,
            ..settings()
        };
        Real(World::new().await, module(Some(settings)))
    }

    fn effects(&self, door: &Real) -> impl Future<Output = usize> + Send {
        let rows = door.0.db.ask("SELECT count(*) FROM reach.preference");
        ready(rows.parse().unwrap())
    }
}

// Verifies: RCH-064, PLT-040. The operations that are built pass the suite of the interface;
// only `identity` calls this one.
#[tokio::test]
async fn the_module_passes_the_suite_for_its_ussd_access() {
    // One case stands on one line. The function that USSD has not is refused by the pages.
    let cases: Vec<&str> = CASES
        .lines()
        .filter(|line| line.contains("\"operation\": \"CheckUssdAccess\""))
        .filter(|line| !line.contains("WLT-2475"))
        .map(|line| line.trim().trim_end_matches(','))
        .collect();
    assert_eq!(cases.len(), 2);
    let cases = format!("[{}]", cases.join(","));
    let elsewhere: Vec<_> = Reach::ALL
        .iter()
        .copied()
        .filter(|code| *code != Reach::USSD_NOT_ENABLED.code())
        .collect();
    let found = Box::pin(run::<_, ReachError>(&Stage, own(), &cases, &elsewhere)).await;
    assert_eq!(found, Vec::<String>::new());
}
