// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Counts of access, the daily check and the closure of a customer.

use kit_contract::shared::closure::{
    CloseRequest, ClosureParticipant, ListObligationsRequest, op as closing,
};
use kit_contract::testing::admitted;
use kit_contract::{Caller, Language};
use kit_ids::CalendarDate;
use reach::measures::{Channel, Measure, Step, Task};
use reach::{GetAccessMeasuresRequest, ReachAccessMeasure, ReachApi, ReachMode, op};

use crate::world::{PERSON, Settings, World, call_of, module, row_text};

const OTHER: &str = kit_contract::testing::OTHER_PERSON;

fn measure(step: Step, screen_reader: bool, insights: bool) -> Measure {
    Measure {
        language: Language::parse("en").unwrap(),
        mode: ReachMode::Standard,
        channel: Channel::App,
        screen_reader,
        insights,
        task: Task::Send,
        step,
    }
}

async fn listed(world: &World) -> Vec<ReachAccessMeasure> {
    let admitted = call_of::<op::GetAccessMeasures>(Caller::Staff, 1, false);
    let today = world.db.ask("SELECT current_date::text");
    let day = CalendarDate::parse(&today).unwrap();
    let request = GetAccessMeasuresRequest { from: day, to: day };
    let module = module(Settings::usual());
    let ctx = &mut world.context();
    let answer = module.get_access_measures(ctx, &admitted, request).await;
    answer.unwrap().measures
}

// Verifies: RCH-080. Nothing that names a person is counted; a screen reader only with the
// consent; a small group is not shown.
#[tokio::test]
async fn counts_name_nobody_and_small_groups_stay_hidden() {
    let world = World::new().await;
    let module = module(Settings::usual());
    let ctx = &mut world.context();
    for _ in 0..9 {
        let one = measure(Step::Started, true, false);
        module.count_access(ctx, &one).await.unwrap();
    }
    assert_eq!(listed(&world).await, []);
    let one = measure(Step::Started, true, false);
    module.count_access(ctx, &one).await.unwrap();
    let one = measure(Step::Succeeded, true, false);
    module.count_access(ctx, &one).await.unwrap();
    let found = listed(&world).await;
    assert_eq!(found.len(), 1);
    let found = &found[0];
    assert!(!found.screen_reader, "no consent");
    assert_eq!(
        (found.started, found.succeeded, found.abandoned),
        (10, 1, 0)
    );
    let columns = "SELECT count(*) FROM information_schema.columns \
                   WHERE table_schema = 'reach' AND table_name = 'access_measure' \
                   AND column_name LIKE '%party%'";
    assert_eq!(world.count(columns), 0);
    for statement in [
        "UPDATE reach.access_measure SET started = started + 1000",
        "UPDATE reach.access_measure SET started = started - 1",
        "UPDATE reach.access_measure SET task = 'pty_01jv000000e00800000000000a'",
        "DELETE FROM reach.access_measure",
    ] {
        assert!(world.as_module(statement).is_err(), "{statement}");
    }
}

/// Counts of today, written as if tries had come one by one.
fn seed(world: &World, reader: bool, tries: u32, good: u32) {
    let statement = format!(
        "INSERT INTO reach.access_measure AS m \
         (language, mode, channel, screen_reader, task, started) \
         VALUES ('en', 'standard', 'app', {reader}, 'send', 1)"
    );
    world.as_module(&statement).unwrap();
    let grow = |column: &str, times: u32| {
        let statement = format!(
            "DO $$ BEGIN FOR i IN 1..{times} LOOP UPDATE reach.access_measure \
             SET {column} = {column} + 1 WHERE screen_reader = {reader}; END LOOP; END $$"
        );
        world.as_module(&statement).unwrap();
    };
    grow("started", tries - 1);
    grow("succeeded", good);
}

// Verifies: RCH-081.
// Example: RCH-081/a.
#[tokio::test]
async fn a_group_that_is_behind_is_raised_once() {
    let world = World::new().await;
    let checking = module(Settings::usual());
    let ctx = &mut world.context();
    assert_eq!(checking.check_access_gaps(ctx).await.unwrap(), 0);
    seed(&world, false, 700, 637);
    seed(&world, true, 300, 246);
    assert_eq!(checking.check_access_gaps(ctx).await.unwrap(), 1);
    assert_eq!(checking.check_access_gaps(ctx).await.unwrap(), 0);
    assert_eq!(world.count("SELECT count(*) FROM reach.kit_outbox"), 1);
    let mut wider = Settings::usual();
    wider.gap = wider.gap.map(|mut gap| {
        gap.threshold_points = 1;
        gap
    });
    assert!(module(wider).check_access_gaps(ctx).await.is_err());
}

// Verifies: RCH-082.
#[tokio::test]
async fn a_closed_customer_leaves_no_preferences_and_owes_nothing() {
    let world = World::new().await;
    world.choose(PERSON, "'on'");
    world.choose(OTHER, "'on'");
    world.join(PERSON, "islamic");
    let module = module(Settings::usual());
    let ctx = &mut world.context();
    let listing = admitted::<closing::ListObligations>(Caller::System).unwrap();
    let request = ListObligationsRequest {
        party_id: PERSON.parse().unwrap(),
    };
    let owed = module.list_obligations(ctx, &listing, request).await;
    assert_eq!(owed.unwrap().obligations, []);
    let close = admitted::<closing::Close>(Caller::System).unwrap();
    for _ in 0..2 {
        let request = CloseRequest {
            party_id: PERSON.parse().unwrap(),
            closure_id: "cas_01jv000000e00800000000000a".parse().unwrap(),
        };
        module.close(ctx, &close, request).await.unwrap();
    }
    let id = row_text(PERSON);
    for table in ["preference", "membership"] {
        let left = format!("SELECT count(*) FROM reach.{table} WHERE party_id = '{id}'");
        assert_eq!(world.count(&left), 0, "{table}");
    }
    assert_eq!(world.count("SELECT count(*) FROM reach.preference"), 1);
}
