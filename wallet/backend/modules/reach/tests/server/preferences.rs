// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `reach.SetPreferences` and `GetPreferences`: refusals, repeats and races first.

use kit_contract::{Caller, Code};
use kit_db::{Cause, DbError};
use kit_errors::codes::general::General;
use reach::{
    GetPreferencesRequest, ReachApi, ReachPreference, ReachUssd, SetPreferencesRequest, op,
};

use crate::world::{PERSON, Settings, World, call_of, module, row_text};

fn ussd_on(etag: &str) -> SetPreferencesRequest {
    SetPreferencesRequest {
        etag: Code::parse(etag).unwrap(),
        mode: None,
        light: None,
        calendar: None,
        read_aloud: None,
        speak_pin_digits: None,
        ussd: Some(ReachUssd::On),
    }
}

async fn set(
    world: &World,
    caller: Caller,
    key: u32,
    another: bool,
    request: SetPreferencesRequest,
) -> Result<ReachPreference, String> {
    let module = module(Settings::usual());
    let admitted = call_of::<op::SetPreferences>(caller, key, another);
    let mut context = world.context();
    let outcome = context
        .transaction_boxed(Cause::operation("reach.SetPreferences"), |tx| {
            let (module, admitted, request) = (&module, &admitted, request.clone());
            Box::pin(async move {
                let answer = module.set_preferences(tx, admitted, request).await;
                Ok::<_, DbError>(answer.map_err(|refusal| format!("{refusal:?}")))
            })
        })
        .await
        .unwrap();
    outcome.map(|answer| answer.preference)
}

async fn get(world: &World, caller: Caller, another: bool) -> ReachPreference {
    let admitted = call_of::<op::GetPreferences>(caller, 1, another);
    let module = module(Settings::usual());
    let answer = module
        .get_preferences(&mut world.context(), &admitted, GetPreferencesRequest {})
        .await;
    answer.unwrap().preference
}

const EVENTS: &str = "SELECT count(*) FROM reach.kit_outbox";

// Verifies: RCH-064. A customer who has never chosen can opt in; a second change of the same
// version is refused and a repeat of the key has no second effect.
#[tokio::test]
async fn a_customer_opts_in_to_ussd_once() {
    let world = World::new().await;
    assert_eq!(
        get(&world, Caller::Customer, false).await.etag.as_str(),
        "0"
    );
    let first = set(&world, Caller::Customer, 1, false, ussd_on("0"))
        .await
        .unwrap();
    assert_eq!(
        (first.ussd, first.etag.as_str()),
        (Some(ReachUssd::On), "1")
    );
    let again = set(&world, Caller::Customer, 1, false, ussd_on("0"))
        .await
        .unwrap();
    assert_eq!(again, first);
    assert_eq!(world.count(EVENTS), 1);
    let stale = set(&world, Caller::Customer, 2, false, ussd_on("0")).await;
    assert!(
        stale
            .unwrap_err()
            .contains(&General::CHANGED_MEANWHILE.code().to_string())
    );
    let reused = set(&world, Caller::Customer, 1, false, ussd_on("1")).await;
    assert!(
        reused
            .unwrap_err()
            .contains(&General::KEY_REUSED.code().to_string())
    );
    let text = set(&world, Caller::Customer, 3, false, ussd_on("one")).await;
    assert!(
        text.unwrap_err()
            .contains(&General::invalid_request("etag").code().to_string())
    );
    assert_eq!(
        get(&world, Caller::Customer, false).await.etag.as_str(),
        "1"
    );
}

// Verifies: RCH-064. Nobody's preferences but one's own can be set: an agent, who acts for
// somebody, changes only the own row.
#[tokio::test]
async fn an_agent_and_another_person_change_nobody_else() {
    let world = World::new().await;
    world.choose(PERSON, "'off'");
    set(&world, Caller::Agent, 1, true, ussd_on("0"))
        .await
        .unwrap();
    set(&world, Caller::Customer, 2, true, ussd_on("1"))
        .await
        .unwrap();
    let own = get(&world, Caller::Customer, false).await;
    assert_eq!(own.ussd, Some(ReachUssd::Off));
    let id = row_text(PERSON);
    let left = format!("SELECT version FROM reach.preference WHERE party_id = '{id}'");
    assert_eq!(world.count(&left), 1);
}

// Verifies: RCH-064. Two changes at once of the same version: one is made.
#[tokio::test(flavor = "multi_thread")]
async fn two_changes_at_once_make_one() {
    let world = World::new().await;
    let (first, second) = tokio::join!(
        set(&world, Caller::Customer, 1, false, ussd_on("0")),
        set(&world, Caller::Customer, 2, false, ussd_on("0")),
    );
    assert_eq!(usize::from(first.is_ok()) + usize::from(second.is_ok()), 1);
    assert_eq!(world.count(EVENTS), 1);
}

// Verifies: RCH-064. The database refuses what a plain statement of the module could do.
#[tokio::test]
async fn the_database_keeps_preferences_and_answers() {
    let world = World::new().await;
    world.choose(PERSON, "'off'");
    set(&world, Caller::Customer, 1, false, ussd_on("1"))
        .await
        .unwrap();
    for statement in [
        "UPDATE reach.preference SET ussd = 'on'",
        "UPDATE reach.preference SET version = version + 1, mode = 'other'",
        "DELETE FROM reach.preference",
        "DELETE FROM reach.answer",
        "UPDATE reach.answer SET answer = 'x'",
        "INSERT INTO reach.answer (caller, operation, key, content, answer) \
         VALUES ('a', 'B', gen_random_uuid(), '{}', '{}')",
    ] {
        assert!(world.as_module(statement).is_err(), "{statement}");
    }
}
