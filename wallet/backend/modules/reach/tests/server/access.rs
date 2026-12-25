// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `reach.CheckUssdAccess` on the real database.

use kit_contract::Caller;
use kit_contract::suite::request;
use kit_contract::testing::admitted;
use kit_errors::GeneralError;
use reach::{CASES, ReachApi, ReachError, UssdSettings, op};

use crate::world::{PERSON, Settings, World, module, row_text};

fn settings() -> UssdSettings {
    Settings::usual().ussd.unwrap()
}

async fn ask(world: &World, settings: Option<UssdSettings>) -> Result<u32, String> {
    let request = request::<op::CheckUssdAccess>(CASES, "ussd is allowed").unwrap();
    let allowed = admitted::<op::CheckUssdAccess>(Caller::System).unwrap();
    let answer = module(Settings {
        ussd: settings,
        ..Settings::usual()
    })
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
    world.choose(PERSON, "'on'");
    assert_eq!(ask(&world, Some(opt_in)).await, Ok(120));
    for refused in [None, Some(forbidden), Some(off)] {
        assert_eq!(ask(&world, refused).await, Err(not_enabled.clone()));
    }
    world.choose(PERSON, "'off'");
    assert_eq!(
        ask(&world, Some(settings())).await,
        Err(not_enabled.clone())
    );
    world.choose(PERSON, "NULL");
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
    let id = row_text(PERSON);
    let insert = |choice: &str| {
        let statement =
            format!("INSERT INTO reach.preference (party_id, ussd) VALUES ('{id}', '{choice}')");
        world.as_module(&statement)
    };
    for choice in ["yes", "", "ON"] {
        assert!(insert(choice).is_err(), "{choice:?}");
    }
    insert("on").unwrap();
    assert!(insert("off").is_err(), "one row for a person");
    assert!(world.as_module("DELETE FROM reach.preference").is_err());
}
