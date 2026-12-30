// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Hand-over limits, pages of kept money and the figures of the samples of a proof.

use std::sync::Arc;

use kit_contract::testing::Ask;
use kit_contract::{Body, Caller, Door, Halted, Module, Operation, UuidText};
use kit_errors::GeneralError;
use wallets::{Fault, HandOver, OPERATIONS, Place, WalletProofResult};

use crate::interface::door;
use crate::safeguarding::{DAY, NEXT, Told, banked, book as posted, item, now, proven, statement};
use crate::unclaimed::{book, due, release, settings};
use crate::world::{World, money};

macro_rules! taken {
    ($result:expr) => {{
        let result = $result;
        assert!(
            matches!(result, Err(Fault::General(GeneralError::ChangedMeanwhile))),
            "{result:?}"
        );
    }};
}

// Verifies: WAL-067.
#[tokio::test(flavor = "multi_thread")]
async fn only_old_and_large_enough_items_go_to_the_authority() {
    let mut rules = settings();
    rules.hand_over = Some(HandOver {
        smallest: vec![money(10)],
        wait_days: 3,
    });
    let world = World::with(rules).await;
    let (_, _, small) = due(&world, 1, 9).await;
    let (_, _, large) = due(&world, 2, 10).await;
    for item in [&small, &large] {
        book(&world, item, world.movement()).await.unwrap();
    }
    let items = |one: &UuidText| [one.clone()];
    taken!(release(&world, &items(&large)).await);
    let kept_since = |days: u32| {
        let _ = world.db.ask(&format!(
            "ALTER TABLE wallet.unclaimed DISABLE TRIGGER USER;
             UPDATE wallet.unclaimed SET kept_on = current_date - {days};
             ALTER TABLE wallet.unclaimed ENABLE TRIGGER USER;"
        ));
    };
    kept_since(2);
    taken!(release(&world, &items(&large)).await);
    kept_since(3);
    taken!(release(&world, &items(&small)).await);
    // All of a list or none of it.
    taken!(release(&world, &[large.clone(), small.clone()]).await);
    release(&world, &items(&large)).await.unwrap();
}

// Verifies: WAL-064.
#[tokio::test(flavor = "multi_thread")]
async fn the_list_of_kept_money_comes_in_pages_that_miss_nothing() {
    let world = World::with(settings()).await;
    let mut made = Vec::new();
    for nth in 1..4 {
        let (_, _, item) = due(&world, nth, 20).await;
        book(&world, &item, world.movement()).await.unwrap();
        made.push(item.as_str().to_owned());
    }
    let door = door(world);
    let page = async |request: serde_json::Value| {
        let operation = Operation::find(OPERATIONS, "ListUnclaimed").unwrap();
        let ask = Ask::new(operation, Caller::System).unwrap();
        let call = ask.from_module(Module::Settlement).call().unwrap();
        match door.call(&call, "ListUnclaimed", Body::new(request)).await {
            Ok(answer) => Ok(answer.into_value()),
            Err(Halted::Refused(refused)) => Err(refused.failure.code().to_string()),
            Err(other) => Err(format!("{other:?}")),
        }
    };
    let ids = |answer: &serde_json::Value| -> Vec<String> {
        let items = answer["items"].as_array().cloned().unwrap_or_default();
        items
            .iter()
            .map(|item| item["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let first = page(serde_json::json!({"pageSize": 2})).await.unwrap();
    let token = first["nextPageToken"].as_str();
    let token = token.unwrap_or_else(|| panic!("{first}"));
    let rest = page(serde_json::json!({"pageSize": 2, "pageToken": token}))
        .await
        .unwrap();
    assert_eq!((ids(&first).len(), ids(&rest).len()), (2, 1));
    assert!(rest.get("nextPageToken").is_none(), "{rest}");
    let mut all = [ids(&first), ids(&rest)].concat();
    all.sort();
    made.sort();
    assert_eq!(all, made);
    for size in [0, 101] {
        let refused = page(serde_json::json!({"pageSize": size})).await;
        assert_eq!(refused.unwrap_err(), "WLT-0002", "{size}");
    }
}

// Verifies: WAL-050, WAL-051.
#[tokio::test(flavor = "multi_thread")]
async fn the_figures_of_the_samples_are_those_of_a_proof() {
    let mut banked = banked().await;
    let world = &banked.world;
    let (a, wallet) = (banked.a, banked.wallet);
    let pays = |name: &'static str, from, to, units| async move {
        world.pay(name, from, to, units, &[]).await.unwrap();
    };
    let mine = Place::Wallet(wallet);
    pays("s1", Place::Account(a), mine, 9_930_000 - 1000).await;
    let out = world.account("2400", None).await;
    pays("s2", mine, Place::Account(out), 130_000).await;
    let transit = world.account("1200", None).await;
    let earned = world.account("4000", None).await;
    posted(world, "s3", transit, earned, 80_000).await;
    posted(world, "s4", a, earned, 20_000).await;
    banked.settings.safeguard_accounts = vec![(money(0).currency(), a)];
    banked.world.configure(banked.settings.clone());
    let told = Arc::new(Told::default());
    *told.0.lock().unwrap() = vec![(a, a, 10_000_000)];
    banked.world.wallets = banked.world.wallets.clone().with_banks(told);
    let door = door(banked.world);
    let world = &door.world;
    let shown = serde_json::json!([item("STATEMENT", 50_000, "transfer", true)]);
    statement(&door, a, DAY, 1, 0, 10_000_000, shown)
        .await
        .unwrap();
    let asked = now(world, false).await.unwrap();
    world.close_before(NEXT).await;
    let daily = proven(world, DAY).await.unwrap();
    for (name, proof) in [("a proof on demand", asked), ("the latest proof", daily)] {
        let samples: serde_json::Value = serde_json::from_str(wallets::CASES).unwrap();
        let cases = samples["cases"].as_array().unwrap();
        let case = cases.iter().find(|case| case["name"] == name).unwrap();
        let sample = &case["answer"]["proof"];
        let units = |field: &str| -> i64 {
            let value = &sample[field]["minorUnits"];
            value.as_str().map_or(0, |text| text.parse().unwrap())
        };
        // A proof with present balances takes no items of a statement as explanation.
        let explained = name == "the latest proof";
        let found = [
            (proof.on_its_way_in, "onItsWayIn"),
            (proof.on_its_way_out, "onItsWayOut"),
            (proof.cover, "cover"),
            (proof.interest_owed, "interestOwed"),
            (proof.required, "required"),
            (proof.own_money, "ownMoney"),
        ];
        for (money, field) in found {
            if explained || field != "ownMoney" {
                assert_eq!(money.minor_units(), units(field), "{name} {field}");
            }
        }
        let account = &proof.accounts[0];
        for (money, field) in [
            (account.statement_balance, "statementBalance"),
            (account.ledger_balance, "ledgerBalance"),
            (account.unexplained, "unexplained"),
        ] {
            let value = &sample["accounts"][0][field]["minorUnits"];
            let wanted: i64 = value.as_str().map_or(0, |text| text.parse().unwrap());
            if explained || field != "unexplained" {
                assert_eq!(money.minor_units(), wanted, "{name} {field}");
            }
        }
        let result = if explained {
            WalletProofResult::Covered
        } else {
            WalletProofResult::Differs
        };
        assert_eq!(proof.result, result, "{name}");
    }
}
