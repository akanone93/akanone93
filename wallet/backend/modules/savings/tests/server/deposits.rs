// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Term deposits: only what was shown is opened, one movement, one closing, one maturity.

use core::sync::atomic::Ordering;
use std::sync::Arc;

use jiff::civil::date;
use savings::ProviderState;
use serde_json::{Value, json};

use crate::outside::wallet;
use crate::world::{World, money};

fn opening(amount: i64, choice: &str) -> Value {
    json!({"productCode": "sample", "termsVersion": 1, "termDays": 30, "rate": {"value": 45000},
        "amount": money(amount), "sourceWalletId": "wal_01m8qedc00e008000000000001",
        "maturityChoice": format!("SAVINGS_MATURITY_CHOICE_{choice}")})
}

async fn jobs(world: &World) {
    let mut context = world.context();
    world.module.run_deposits(&mut context).await.unwrap();
}

fn balance(world: &World) -> i64 {
    world.module.outside().state().balance(wallet("01"))
}

fn moved(world: &World) -> usize {
    world.module.outside().state().moved.len()
}

fn states(world: &World) -> String {
    world
        .db
        .ask("SELECT coalesce(string_agg(state, ' ' ORDER BY state), '') FROM savings.deposit")
}

// Verifies: SAV-030, SAV-031.
#[tokio::test(flavor = "multi_thread")]
async fn only_what_was_shown_is_opened_and_only_once() {
    let world = World::new().await;
    let mut stale = opening(100_000, "PAY_OUT");
    stale["rate"] = json!({"value": 46000});
    let refused = world.approved("OpenDeposit", 1, stale).await;
    assert_eq!(refused, Err("WLT-2006".to_owned()));
    let small = world
        .approved("OpenDeposit", 2, opening(999, "PAY_OUT"))
        .await;
    assert_eq!(small, Err("WLT-2006".to_owned()));
    let request = opening(100_000, "PAY_OUT");
    let first = world
        .approved("OpenDeposit", 3, request.clone())
        .await
        .unwrap();
    // The rate ends; a repeat still answers the same deposit.
    world.module.outside().state().settings.terms.clear();
    let again = world.approved("OpenDeposit", 3, request).await.unwrap();
    assert_eq!(first, again);
    assert_eq!((moved(&world), balance(&world)), (1, 0));
    assert_eq!(states(&world), "open");
}

// Verifies: SAV-032. Example: SAV-032/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_provider_without_an_answer_is_enquired_and_money_is_booked_once() {
    let world = World::new().await;
    world.module.outside().state().settings.connected = true;
    world.module.outside().deaf.store(true, Ordering::SeqCst);
    let request = opening(5000, "PAY_OUT");
    let unknown = world.approved("OpenDeposit", 1, request).await;
    assert!(unknown.unwrap_err().starts_with("unknown"));
    jobs(&world).await;
    assert_eq!((states(&world).as_str(), moved(&world)), ("opening", 0));
    world.module.outside().deaf.store(false, Ordering::SeqCst);
    jobs(&world).await;
    jobs(&world).await;
    assert_eq!((states(&world).as_str(), moved(&world)), ("open", 1));
    let refused = World::new().await;
    refused.module.outside().state().settings.connected = true;
    refused.module.outside().state().provider_answer = ProviderState::Refused;
    let done = refused
        .approved("OpenDeposit", 1, opening(5000, "PAY_OUT"))
        .await;
    assert_eq!(
        done.unwrap()["deposit"]["state"],
        "SAVINGS_DEPOSIT_STATE_FAILED"
    );
    assert!(refused.module.outside().state().reserved.is_empty());
    assert_eq!(moved(&refused), 0);
}

// Verifies: SAV-038, SAV-070. Example: SAV-038/a.
#[tokio::test(flavor = "multi_thread")]
async fn early_closing_is_once_partial_only_by_the_terms_and_free_while_cooling_off() {
    let world = World::new().await;
    world.module.outside().state().settings.cooling_off_days = 14;
    let made = world
        .approved("OpenDeposit", 1, opening(100_000, "PAY_OUT"))
        .await;
    let id = made.unwrap()["deposit"]["id"].clone();
    let half = json!({"depositId": id, "amount": money(50_000)});
    let partial = world.approved("CloseDeposit", 2, half).await;
    assert_eq!(partial, Err("WLT-2004".to_owned()));
    world.module.outside().state().today = date(2026, 12, 14);
    let whole = json!({"depositId": id});
    let closed = world
        .approved("CloseDeposit", 3, whole.clone())
        .await
        .unwrap();
    assert_eq!(closed["closing"]["coolingOff"], true);
    assert_eq!(closed["closing"]["amountReceived"], money(100_000));
    let again = world
        .approved("CloseDeposit", 3, whole.clone())
        .await
        .unwrap();
    assert_eq!(again, closed);
    let second = world.approved("CloseDeposit", 4, whole).await;
    assert_eq!(second, Err("WLT-2005".to_owned()));
    assert_eq!((moved(&world), balance(&world)), (2, 100_000));
}

// Verifies: SAV-034, SAV-035, SAV-036, SAV-037. Example: SAV-034/a.
// Example: SAV-036/a.
#[tokio::test(flavor = "multi_thread")]
async fn maturity_waits_for_a_business_day_and_is_carried_out_once() {
    let world = World::new().await;
    // 30 days from 3 December end on Saturday, 2 January.
    world.module.outside().state().today = date(2026, 12, 3);
    let made = world
        .approved("OpenDeposit", 1, opening(100_000, "PAY_OUT"))
        .await;
    let id = made.unwrap()["deposit"]["id"].clone();
    for day in [date(2026, 12, 19), date(2026, 12, 30), date(2027, 1, 2)] {
        world.module.outside().state().today = day;
        jobs(&world).await;
        jobs(&world).await;
    }
    assert_eq!(states(&world), "open");
    let choice = json!({"depositId": id, "choice": "SAVINGS_MATURITY_CHOICE_RENEW_ALL"});
    let late = world.approved("SetMaturityChoice", 2, choice).await;
    assert_eq!(late, Err("WLT-2003".to_owned()));
    world.module.outside().state().today = date(2027, 1, 4);
    jobs(&world).await;
    jobs(&world).await;
    assert_eq!(states(&world), "paid_out");
    // 32 days at 4.5% on 100,000 are 395, less 20 tax.
    assert_eq!((moved(&world), balance(&world)), (2, 100_375));
    let told = world
        .db
        .ask("SELECT count(*) FROM savings.kit_outbox WHERE kind LIKE 'savings.depositMaturing%'");
    assert_eq!(told, "3");
}

// Verifies: SAV-037.
#[tokio::test(flavor = "multi_thread")]
async fn a_renewal_happens_once_and_a_closed_wallet_waits_for_staff() {
    for choice in ["RENEW_PRINCIPAL", "RENEW_ALL"] {
        let world = World::new().await;
        let request = opening(100_000, choice);
        world.approved("OpenDeposit", 1, request).await.unwrap();
        world.module.outside().state().today = date(2026, 12, 31);
        world.module.outside().deaf.store(true, Ordering::SeqCst);
        jobs(&world).await;
        world.module.outside().deaf.store(false, Ordering::SeqCst);
        jobs(&world).await;
        jobs(&world).await;
        assert_eq!(states(&world), "open renewed", "{choice}");
        assert_eq!(moved(&world), 2);
        let paid = if choice == "RENEW_ALL" { 0 } else { 352 };
        assert_eq!(balance(&world), paid, "{choice}");
    }
    let world = World::new().await;
    let request = opening(100_000, "PAY_OUT");
    world.approved("OpenDeposit", 1, request).await.unwrap();
    world.module.outside().state().today = date(2026, 12, 31);
    let source = wallet("01").to_string();
    world
        .module
        .outside()
        .state()
        .wallets
        .get_mut(&source)
        .unwrap()
        .can_receive = false;
    jobs(&world).await;
    assert_eq!((states(&world).as_str(), moved(&world)), ("matured", 1));
    assert_eq!(world.module.outside().state().staff.len(), 1);
}

// Verifies: SAV-031, SAV-037.
#[tokio::test(flavor = "multi_thread")]
async fn the_database_keeps_the_states_and_the_fixed_terms() {
    let world = World::new().await;
    let request = opening(100_000, "PAY_OUT");
    world.approved("OpenDeposit", 1, request).await.unwrap();
    let cause = "SELECT kit.open_cause('by-hand', sha256('a'), 'savings.Deposits', \
         '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL)";
    for statement in [
        "UPDATE savings.deposit SET rate_ppm = 90000",
        "UPDATE savings.deposit SET state = 'closed'",
        "SELECT 1 / (savings.claim_closing(id, 'x', amount, 100000, 0, '2026-12-02') \
         <> 'OVER')::integer FROM savings.deposit",
    ] {
        let role = "SET LOCAL ROLE savings_write";
        let steps = ["BEGIN", cause, role, statement, "COMMIT"];
        assert!(world.db.psql("savings", &steps).is_err(), "{statement}");
    }
}

// Verifies: SAV-032, SAV-037, SAV-038.
#[tokio::test(flavor = "multi_thread")]
#[expect(
    clippy::disallowed_methods,
    reason = "a stop is a task that ends by itself"
)]
async fn a_stop_at_any_step_of_a_deposit_pays_and_takes_once() {
    for close_early in [true, false] {
        for step in 1.. {
            let world = Arc::new(World::new().await);
            let go = move |world: Arc<World>| async move {
                let request = opening(100_000, "PAY_OUT");
                let made = world.approved("OpenDeposit", 1, request).await.unwrap();
                if close_early {
                    let whole = json!({"depositId": made["deposit"]["id"]});
                    world.approved("CloseDeposit", 2, whole).await.unwrap();
                } else {
                    world.module.outside().state().today = date(2026, 12, 31);
                    jobs(&world).await;
                }
            };
            world.stop.0.store(step, Ordering::SeqCst);
            let stopped = tokio::spawn(go(world.clone())).await.is_err();
            world.stop.0.store(0, Ordering::SeqCst);
            go(world.clone()).await;
            jobs(&world).await;
            let end = if close_early { "closed" } else { "paid_out" };
            assert_eq!(
                (states(&world).as_str(), moved(&world)),
                (end, 2),
                "step {step}"
            );
            if !stopped {
                assert!(step > 3, "the flow has boundaries");
                break;
            }
        }
    }
}
