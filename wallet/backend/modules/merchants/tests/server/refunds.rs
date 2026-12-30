// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money given back.

use merchants::{Moved, Stand};

use crate::help::refund;
use crate::seed::{CASHIER, MANAGER, ME, SHOP, movement, quote};
use crate::stage::{money, stage};
use crate::world::World;
use serde_json::json;

async fn opened(words: &str) -> World {
    stage(words.to_owned()).await
}

impl World {
    /// `movement` says how the refund of the quote of the samples stands.
    async fn gives_back(&self, number: u32, stand: Stand) {
        let moved = Moved::Refund {
            quote: Some(quote()),
            refund: None,
            stand,
        };
        let id = movement(number);
        self.outside.state().moved.insert(id.to_string(), moved);
        let done = self.module.movement_ended(&mut self.context(), id).await;
        crate::help::told(done).unwrap();
    }

    fn back(&self) -> String {
        self.db
            .ask("SELECT refunded || ' ' || state FROM merchants.payment")
    }
}

// Verifies: MER-060 (P, I), MER-065 (P, I).
#[tokio::test(flavor = "multi_thread")]
async fn refunds_side_by_side_never_pass_the_amount() {
    let world = opened("shop+paid+funds").await;
    // Whoever waited too long for the others is told to ask again with the same key, and does.
    let asks = async |key, amount| {
        for _ in 0..20 {
            let answer = world.does(ME, "PrepareRefund", key, refund(amount)).await;
            if answer != Err("WLT-0010".to_owned()) {
                return answer;
            }
        }
        Err("no answer".to_owned())
    };
    let done = tokio::join!(asks(1, 400), asks(2, 400), asks(3, 400), asks(4, 201));
    let all = [done.0, done.1, done.2, done.3];
    let sum = world
        .db
        .ask("SELECT sum(amount) FROM merchants.refund WHERE state <> 'refused'");
    assert!(sum.parse::<i64>().unwrap() <= 1000, "{all:?}");
    assert!(
        all.iter()
            .filter_map(|d| d.as_ref().err())
            .all(|code| code == "WLT-1117"),
        "{all:?}"
    );
    assert_eq!(
        world.does(ME, "PrepareRefund", 9, refund(1001)).await,
        Err("WLT-1117".to_owned())
    );
}

// Verifies: MER-065 (P, I), MER-064 (S).
#[tokio::test(flavor = "multi_thread")]
async fn a_refund_counts_once_and_a_refused_one_not_at_all() {
    let world = opened("shop+paid+funds").await;
    let first = world
        .does(ME, "PrepareRefund", 1, refund(400))
        .await
        .unwrap();
    assert_eq!(
        world
            .does(ME, "PrepareRefund", 1, refund(400))
            .await
            .unwrap(),
        first
    );
    assert_eq!(world.asked("quote_refund"), 1);
    world.gives_back(9, Stand::Running).await;
    assert_eq!(
        world.does(ME, "PrepareRefund", 2, refund(601)).await,
        Err("WLT-1117".to_owned())
    );
    world.gives_back(9, Stand::Completed).await;
    world.gives_back(9, Stand::Completed).await;
    world.gives_back(9, Stand::NotPaid).await;
    assert_eq!(world.back(), "400 refunded_part");
    assert_eq!(world.published("refundMade"), 1);
    let world = opened("shop+paid+funds").await;
    world
        .does(ME, "PrepareRefund", 1, refund(1000))
        .await
        .unwrap();
    world.gives_back(9, Stand::NotPaid).await;
    assert_eq!(world.back(), "0 received");
    world
        .does(ME, "PrepareRefund", 2, refund(1000))
        .await
        .unwrap();
}

// Verifies: MER-065 (I).
#[tokio::test(flavor = "multi_thread")]
async fn a_refund_that_nobody_approved_gives_its_part_back() {
    let world = opened("shop+paid+funds").await;
    world
        .does(ME, "PrepareRefund", 1, refund(1000))
        .await
        .unwrap();
    assert!(world.does(ME, "PrepareRefund", 2, refund(1)).await.is_err());
    world.later(901);
    assert!(world.tends().await);
    world
        .does(ME, "PrepareRefund", 3, refund(1000))
        .await
        .unwrap();
}

// Verifies: MER-061 (S, U).
#[tokio::test(flavor = "multi_thread")]
async fn a_person_stays_below_the_own_limits() {
    let world = opened("shop+cashier+manager+paid+funds").await;
    // The cashier of the samples has no right to refund, and does not see the payment.
    assert!(
        world
            .does(CASHIER, "PrepareRefund", 1, refund(1))
            .await
            .is_err()
    );
    let limits = |one: i64, day: i64| {
        json!({"merchantId": crate::seed::MERCHANT, "shopId": SHOP, "partyId": MANAGER,
            "role": "MERCHANT_ROLE_MANAGER", "refundLimit": money(one), "refundDayLimit": money(day),
            "rights": ["MERCHANT_RIGHT_SELL", "MERCHANT_RIGHT_REFUND", "MERCHANT_RIGHT_MANAGE"]})
    };
    world
        .does(ME, "UpdateAccess", 2, limits(300, 500))
        .await
        .unwrap();
    let asks = |key, amount| world.does(MANAGER, "PrepareRefund", key, refund(amount));
    assert_eq!(asks(3, 301).await, Err("WLT-2107".to_owned()));
    let done = tokio::join!(asks(4, 300), asks(5, 300));
    assert_eq!(
        usize::from(done.0.is_ok()) + usize::from(done.1.is_ok()),
        1,
        "{done:?}"
    );
    asks(6, 200).await.unwrap();
    assert_eq!(asks(7, 1).await, Err("WLT-2107".to_owned()));
}

// Verifies: MER-063 (P, I), MER-062 (U).
#[tokio::test(flavor = "multi_thread")]
async fn a_refund_needs_money_and_takes_the_unsettled_first() {
    let world = opened("shop+paid").await;
    world.outside.state().funds.unsettled = 300;
    world.outside.state().funds.wallet = 100;
    assert_eq!(
        world.does(ME, "PrepareRefund", 1, refund(401)).await,
        Err("WLT-2109".to_owned())
    );
    let done = world
        .does(ME, "PrepareRefund", 2, refund(400))
        .await
        .unwrap();
    assert_eq!(done["refund"]["fromUnsettled"], money(300));
    assert_eq!(done["refund"]["fromWallet"], money(100));
    // Without an answer about the money nothing is given back.
    world.outside.state().silent.insert("funds");
    assert_eq!(
        world.does(ME, "PrepareRefund", 3, refund(1)).await,
        Err("WLT-0010".to_owned())
    );
    world.outside.state().silent.clear();
    world.later(2_592_001);
    assert_eq!(
        world.does(ME, "PrepareRefund", 4, refund(1)).await,
        Err("WLT-2108".to_owned())
    );
}

// Verifies: MER-066 (F).
#[tokio::test(flavor = "multi_thread")]
async fn a_refund_without_an_answer_stays_open_and_counts() {
    let world = opened("shop+paid+funds").await;
    world.outside.state().silent.insert("quote_refund");
    let lost = world.does(ME, "PrepareRefund", 1, refund(700)).await;
    assert_eq!(lost, Err("WLT-0010".to_owned()));
    world.outside.state().silent.clear();
    assert_eq!(
        world.does(ME, "PrepareRefund", 2, refund(700)).await,
        Err("WLT-1117".to_owned())
    );
    // The same request goes on where it stopped.
    world
        .does(ME, "PrepareRefund", 1, refund(700))
        .await
        .unwrap();
    assert_eq!(world.db.ask("SELECT count(*) FROM merchants.refund"), "1");
}
