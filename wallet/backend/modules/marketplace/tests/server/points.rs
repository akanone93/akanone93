// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Points: never spent twice, never below zero, with debt, expiry and the statement.

use marketplace::{PointRate, RewardKind};
use serde_json::{Value, json};

use crate::offers::{completed, points_tenth, xaf, xpa};
use crate::world::World;

/// One minor unit for each point.
pub(crate) fn rate() -> PointRate {
    PointRate {
        money: xaf(1),
        points: 1,
    }
}

async fn redeem(world: &World, key: u32, points: i64) -> Result<Value, String> {
    let request = json!({ "points": points.to_string() });
    world.customer_does("RedeemPoints", key, request).await
}

async fn balance(world: &World) -> (String, String, String) {
    let answer = world
        .customer_does("GetPoints", 90, json!({}))
        .await
        .unwrap();
    let part = |name: &str| answer[name].as_str().unwrap_or("0").to_owned();
    (part("open"), part("pending"), part("debt"))
}

fn three(open: &str, pending: &str, debt: &str) -> (String, String, String) {
    (open.to_owned(), pending.to_owned(), debt.to_owned())
}

// Verifies: MKT-082, MKT-083. Example: MKT-083/a.
#[tokio::test(flavor = "multi_thread")]
#[expect(
    clippy::disallowed_methods,
    reason = "tasks of their own run at one moment"
)]
async fn two_redemptions_at_one_moment_do_not_spend_a_point_twice() {
    let world = World::new().await;
    world.others.said().rate = Some(rate());
    world.lot("0a", 500, "1 year");
    let (first, second) = (world.clone(), world.clone());
    let both = (
        tokio::spawn(async move { redeem(&first, 1, 400).await }),
        tokio::spawn(async move { redeem(&second, 2, 400).await }),
    );
    let mut said = [both.0.await.unwrap(), both.1.await.unwrap()].map(|done| done.map(|_| ()));
    said.sort();
    assert_eq!(said, [Ok(()), Err("WLT-2220".to_owned())]);
    assert_eq!(balance(&world).await, three("100", "0", "0"));
    // Below the minimum and beyond the balance.
    assert_eq!(redeem(&world, 3, 99).await, Err("WLT-2220".to_owned()));
    assert_eq!(redeem(&world, 4, 101).await, Err("WLT-2220".to_owned()));
}

// Verifies: MKT-082, MKT-083. No answer keeps the points held; a refusal gives them back.
#[tokio::test(flavor = "multi_thread")]
async fn a_redemption_without_an_answer_holds_its_points_and_a_refused_one_frees_them() {
    let world = World::new().await;
    world.others.said().rate = Some(rate());
    world.lot("0a", 500, "1 year");
    world.others.said().engine_down = true;
    assert_eq!(redeem(&world, 1, 400).await, Err("WLT-0010".to_owned()));
    assert_eq!(balance(&world).await, three("100", "0", "0"));
    assert_eq!(redeem(&world, 2, 400).await, Err("WLT-2220".to_owned()));
    world.others.said().engine_down = false;
    let answer = redeem(&world, 1, 400).await.unwrap();
    assert_eq!(answer, redeem(&world, 1, 400).await.unwrap());
    assert_eq!(answer["value"]["minorUnits"], "400");
    let asked = world.others.said().rewards.clone();
    assert!(asked.iter().all(|a| *a == asked[0]));
    assert_eq!(asked[0].kind, RewardKind::PointsRedeem);
    assert_eq!(asked[0].points, Some(xpa(400)));
    world.finished(asked[0].movement, false).await;
    world.finished(asked[0].movement, false).await;
    assert_eq!(balance(&world).await, three("500", "0", "0"));
    world.others.said().no_cover = true;
    assert_eq!(redeem(&world, 3, 400).await, Err("WLT-1003".to_owned()));
    assert_eq!(balance(&world).await, three("500", "0", "0"));
    // No rate, no redemption.
    world.others.said().rate = None;
    assert_eq!(redeem(&world, 4, 400).await, Err("WLT-0010".to_owned()));
}

// Verifies: MKT-080, MKT-084, MKT-085. Example: MKT-084/a.
#[tokio::test(flavor = "multi_thread")]
async fn a_refund_of_spent_points_becomes_debt_that_later_earnings_pay() {
    let world = World::new().await;
    world.others.said().rate = Some(rate());
    world.offer(1, "offer.points", points_tenth()).await;
    world.completes(&completed(1, 1_000)).await;
    assert_eq!(balance(&world).await, three("0", "100", "0"));
    assert_eq!(
        redeem(&world, 2, 100).await,
        Err("WLT-2220".to_owned()),
        "pending"
    );
    world.hold_passes();
    world.settles().await;
    assert_eq!(balance(&world).await, three("100", "0", "0"));
    redeem(&world, 3, 100).await.unwrap();
    world.gives_back(1, 901, 1_000).await;
    assert_eq!(balance(&world).await, three("0", "0", "100"));
    world.others.said().rewards.clear();
    world.completes(&completed(2, 1_300)).await;
    world.hold_passes();
    world.pays().await;
    let asked = world.others.said().rewards.clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].points, Some(xpa(30)));
    world.finished(asked[0].movement, true).await;
    assert_eq!(balance(&world).await, three("30", "0", "0"));
    let answer = world
        .customer_does("GetPoints", 91, json!({}))
        .await
        .unwrap();
    let kinds: Vec<&str> = answer["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        ["earned", "deducted", "deducted", "redeemed", "earned"]
    );
}

// Verifies: MKT-081, MKT-085.
#[tokio::test(flavor = "multi_thread")]
async fn points_end_oldest_first_with_a_notice_before() {
    let world = World::new().await;
    world.others.said().rate = Some(rate());
    world.lot("0a", 100, "10 days");
    world.lot("0b", 200, "1 year");
    world.lot("0c", 300, "-1 second");
    // What has ended cannot be spent, also before the job has run.
    assert_eq!(redeem(&world, 1, 301).await, Err("WLT-2220".to_owned()));
    redeem(&world, 2, 150).await.unwrap();
    let lots = "SELECT string_agg(remaining::text, ' ' ORDER BY expires_at) FROM market.points_lot";
    assert_eq!(world.one(lots), "300 0 150");
    world.lot("0d", 120, "10 days");
    for expected in [1, 0] {
        let mut context = world.context();
        let ended = world.module.expire_points(&mut context).await.unwrap();
        assert_eq!(ended, expected);
    }
    let notices = "SELECT count(*) FROM market.kit_outbox WHERE kind LIKE 'market.pointsExpiring%'";
    assert_eq!(world.one(notices), "1");
    assert_eq!(balance(&world).await, three("270", "0", "0"));
    world.others.said().rewards.clear();
    world.pays().await;
    let asked = world.others.said().rewards.clone();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].points, Some(xpa(300)));
    assert_eq!(asked[0].money, None);
    world.finished(asked[0].movement, true).await;
    assert_eq!(world.pays().await, 0);
    let mut context = world.context();
    world
        .module
        .report_points_value(&mut context)
        .await
        .unwrap();
    assert_eq!(world.others.said().reports, [(xaf(270), xaf(0))]);
}
