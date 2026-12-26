// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The company account: what is refused, what happens once and what two at the
//! same time get.

use business::Application;
use kit_contract::testing::{COMPANY, OTHER_PERSON, PERSON};

use crate::asking::party;
use crate::world::{World, id};

fn application(owners: &[&str]) -> Application {
    Application {
        organisation: party(COMPANY),
        owners: owners.iter().map(|o| party(o)).collect(),
        region: Some("north".to_owned()),
    }
}

// Verifies: BUS-001.
#[tokio::test(flavor = "multi_thread")]
async fn an_approved_application_makes_one_account_however_often_it_is_told() {
    let world = World::empty().await;
    let app = id("app", "a");
    world
        .others
        .said()
        .applications
        .insert(app.clone(), application(&[PERSON]));
    let (mut one, mut two) = (world.context(), world.context());
    let (first, second) = tokio::join!(
        world
            .module
            .company_onboarded(&mut one, &app, party(COMPANY)),
        world
            .module
            .company_onboarded(&mut two, &app, party(COMPANY)),
    );
    first.unwrap();
    second.unwrap();
    let mut again = world.context();
    world
        .module
        .company_onboarded(&mut again, &app, party(COMPANY))
        .await
        .unwrap();
    assert_eq!(
        world.one(
            "SELECT concat_ws(' ', count(*), min(mode), min(state),
            min(cardinality(wallet_ids)), min(region_code)) FROM business.account"
        ),
        "1 single_owner active 1 north"
    );
    assert_eq!(
        world.one(
            "SELECT concat_ws(' ', count(*), min(state), bool_and(administer),
            count(relation_id)) FROM business.member"
        ),
        "1 active t 1"
    );
    assert_eq!(world.others.said().wallets.len(), 1);
    // Another application for the same organisation makes no second account.
    let other = id("app", "h");
    world
        .others
        .said()
        .applications
        .insert(other.clone(), application(&[OTHER_PERSON]));
    let done = world
        .module
        .company_onboarded(&mut again, &other, party(COMPANY))
        .await;
    assert!(done.is_err());
    assert_eq!(world.users(), "1");
}

// Verifies: BUS-001, BUS-007.
#[tokio::test(flavor = "multi_thread")]
async fn without_an_answer_nothing_is_made_and_two_owners_are_a_team() {
    let world = World::empty().await;
    let app = id("app", "a");
    world
        .others
        .said()
        .applications
        .insert(app.clone(), application(&[PERSON, OTHER_PERSON]));
    world.others.said().down = true;
    let mut context = world.context();
    let done = world
        .module
        .company_onboarded(&mut context, &app, party(COMPANY))
        .await;
    assert!(done.is_err());
    assert_eq!(world.one("SELECT count(*) FROM business.account"), "0");
    world.others.said().down = false;
    let wrong = world
        .module
        .company_onboarded(&mut context, &app, party(OTHER_PERSON))
        .await;
    assert!(wrong.is_err());
    world
        .module
        .company_onboarded(&mut context, &app, party(COMPANY))
        .await
        .unwrap();
    assert_eq!(world.one("SELECT mode FROM business.account"), "team");
}
