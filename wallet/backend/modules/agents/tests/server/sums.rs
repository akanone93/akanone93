// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The sums of commission and float against a second calculation of the same figures.

use serde_json::{Value, json};

use crate::seed;
use crate::world::{ME, World};

const OTHER: &str = "pty_01jv000000e00800000000000s";

fn minor(money: &Value) -> i64 {
    let digits = money["minorUnits"].as_str().unwrap_or("0");
    digits.parse().unwrap()
}

/// The net of the item `i`, as the rows below are made.
fn net(i: i64) -> i64 {
    i % 97 * 13 + 1
}

// Verifies: AGT-072, AGT-073.
#[tokio::test]
async fn the_commission_paid_and_listed_is_the_sum_of_its_items() {
    let world = World::new().await;
    world.network();
    world.by_hand(&[format!(
        "INSERT INTO agents.commission (movement_id, receiver_id, outlet_id, currency, \
         gross_minor, tax_minor, net_minor, earned_on) SELECT 'mov_' || lpad(i::text, 26, '0'), \
         '{ME}', '{}', 'ETB', i % 97 * 13 + 1 + i % 7, i % 7, i % 97 * 13 + 1, '2026-11-30' \
         FROM generate_series(1, 120) AS i",
        seed::outlet(1)
    )]);
    let expected: i64 = (1..=120).map(net).sum();
    world.module.tend(&mut world.context(), 50).await.unwrap();
    let paid = "SELECT concat(count(*), ':', sum(amount_minor)) FROM agents.commission_payout";
    assert_eq!(world.db.ask(paid), format!("1:{expected}"));
    let (mut listed, mut items, mut page) = (0, 0, json!({}));
    for key in 1..=4 {
        let found = world
            .agent_does("GetCommission", key, page.clone())
            .await
            .unwrap();
        for item in found["items"].as_array().unwrap() {
            listed += minor(&item["net"]);
            items += 1;
            assert_eq!(
                minor(&item["gross"]) - minor(&item["tax"]),
                minor(&item["net"])
            );
        }
        let Some(token) = found["nextPageToken"].as_str() else {
            break;
        };
        page = json!({"pageToken": token});
    }
    assert_eq!((items, listed), (120, expected));
    // The statement is made from the same items, each known to its form (see `outside`).
    let ask = json!({"period": "2026-11"});
    let made = world.agent_does("GetStatement", 9, ask).await.unwrap();
    assert!(made["documentId"].is_string());
    let paper = world.outside.state().paper.clone().unwrap();
    assert_eq!(paper.blocks.len(), 2);
    let Some(kit_document::Block::Table { rows, .. }) = paper.blocks.last() else {
        unreachable!("no table");
    };
    assert_eq!(rows.len(), 120);
    assert!(
        rows.iter().all(|row| row[5].starts_with("mov_")),
        "each names its payout"
    );
}

/// Float that came and went at an outlet `ago` days before today.
fn flow(outlet: usize, ago: i64, net: i64, number: i64) -> String {
    format!(
        "INSERT INTO agents.float_flow (movement_id, outlet_id, at, net_minor) VALUES \
         ('mov_{number:026}', '{}', date_trunc('day', now(), 'UTC') - interval '{ago} days' \
         + interval '1 second', {net})",
        seed::outlet(outlet)
    )
}

// Verifies: AGT-031, AGT-012.
#[tokio::test]
async fn the_float_figures_are_those_of_the_flows() {
    let world = World::new().await;
    world.network();
    let mut rows = Vec::new();
    let (mut spent, days) = (0, 10_i64);
    for day in 1..=days {
        let (out, back) = (day * 1_000_000, day * 1_000);
        rows.push(flow(1, day, -out, day * 10));
        rows.push(flow(1, day, back, day * 10 + 1));
        spent += out - back;
    }
    // Today counts in the totals of the day and not in the threshold.
    let today = [500_i64, -300, 200, -7];
    for (number, net) in (1000..).zip(today) {
        rows.push(flow(2, 0, net, number));
    }
    rows.push(format!(
        "UPDATE agents.agent SET super_agent_id = '{ME}' WHERE party_id = '{OTHER}'"
    ));
    world.by_hand(&rows);
    let request = json!({"outletId": seed::outlet(1)});
    let float = world.agent_does("GetFloat", 1, request).await.unwrap();
    // Half a day of the average spent (five tenths).
    let expected = spent * 5 / (days * 10);
    assert_eq!(minor(&float["threshold"]), expected);
    let request = json!({"agentId": OTHER});
    let seen = world.agent_does("GetAgent", 2, request).await.unwrap();
    let outlet = &seen["supervised"]["outlets"][0];
    let came: i64 = today.iter().filter(|n| **n > 0).sum();
    let went: i64 = -today.iter().filter(|n| **n < 0).sum::<i64>();
    let shown = (minor(&outlet["dayIn"]), minor(&outlet["dayOut"]));
    assert_eq!(shown, (came, went), "{seen}");
}
