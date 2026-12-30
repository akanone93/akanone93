// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The end of a payout account by its owner, with stand-ins for `merchants` and `agents`.

use kit_contract::testing::Ask;
use kit_contract::{Admitted, Caller, Code, Declared, Module};
use settlement::*;

use crate::world::{MERCHANT, World};

fn ask(module: Module, another: bool) -> Admitted<op::EndPayoutAccount> {
    let ask = Ask::new(op::EndPayoutAccount::OPERATION, Caller::System).unwrap();
    let ask = ask.from_module(module);
    let ask = if another { ask.another() } else { ask };
    Admitted::check(&ask.call().unwrap()).unwrap()
}

fn request(account: &str) -> EndPayoutAccountRequest {
    EndPayoutAccountRequest {
        counterparty: Code::parse(MERCHANT).unwrap(),
        destination_id: Code::parse(account).unwrap(),
    }
}

fn state(world: &World, account: &str) -> String {
    world.ask(&format!(
        "SELECT concat(ended, ',', returned, ',', guard_pending) \
         FROM settlement.payout_account WHERE destination_id = '{account}'"
    ))
}

/// A world in which the person of the pass has two accounts.
async fn with_accounts() -> World {
    let world = World::new().await;
    let party = kit_contract::testing::PERSON;
    for account in ["older", "newer"] {
        let insert = format!(
            "INSERT INTO settlement.payout_account (counterparty, destination_id, party_id) \
             VALUES ('{MERCHANT}', '{account}', '{party}')"
        );
        let cause = "SELECT kit.open_cause('test', sha256('a'), 'settlement.Test', \
            '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
        let statements = ["BEGIN", cause, &insert, "COMMIT"];
        world.db.psql("postgres", &statements).unwrap();
    }
    world
}

// Verifies: GRD-014, ARC-087, STL-003.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_owner_ends_an_account_and_it_stays_ended() {
    let world = with_accounts().await;
    let module = &world.module;
    let mut context = world.context();
    let other = ask(Module::Merchants, true);
    let found = module.end_payout_account(&mut context, &other, request("newer"));
    assert!(found.await.is_err(), "another person");
    assert_eq!(state(&world, "newer"), "f,f,f");
    // The guard does not answer: the account is ended here and the end is asked for again.
    let owner = ask(Module::Merchants, false);
    let found = module.end_payout_account(&mut context, &owner, request("newer"));
    assert!(found.await.is_err());
    assert_eq!(state(&world, "newer"), "t,f,t");
    // Older accounts wait for a new confirmation.
    assert_eq!(state(&world, "older"), "f,t,f");
    let revived = world.refused(
        "UPDATE settlement.payout_account SET ended = false WHERE destination_id = 'newer'",
    );
    assert_ne!(revived, "");
    world.parts.state().guard_ends = true;
    module.resume(&mut world.context()).await.unwrap();
    assert_eq!(state(&world, "newer"), "t,f,f");
    let again = module.end_payout_account(&mut context, &owner, request("newer"));
    assert_eq!(
        again.await.unwrap().destination.destination_id.as_str(),
        "newer"
    );
    assert_eq!(world.parts.state().ended_entries, ["newer", "newer"]);
}

// Verifies: ARC-021, GRD-014.
#[tokio::test(flavor = "multi_thread")]
async fn an_end_that_stops_at_any_boundary_is_complete_after_a_repeat() {
    for nth in 1..=3 {
        let world = with_accounts().await;
        world.parts.state().guard_ends = true;
        let owner = ask(Module::Merchants, false);
        let mut context = world.context();
        assert_eq!(world.module.stop_at(nth), 0);
        let stopped = world
            .module
            .end_payout_account(&mut context, &owner, request("newer"));
        assert!(stopped.await.is_err(), "{nth}");
        let again = world
            .module
            .end_payout_account(&mut context, &owner, request("newer"));
        assert!(again.await.is_ok(), "{nth}");
        assert_eq!(state(&world, "newer"), "t,f,f", "{nth}");
        assert_eq!(state(&world, "older"), "f,t,f", "{nth}");
    }
}
