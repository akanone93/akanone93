// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The summary of a year, the months of expenses saved and the tips.

use insights::{Entry, Holding, OwnAccount, TipKind, TipRule, TipRules};
use kit_contract::testing::PERSON;
use kit_ids::Instant;
use serde_json::{Value, json};

use crate::others::{ACCOUNT, account, entry};
use crate::world::{World, person};

/// 1,000.00 of groceries in each of the six months before December.
fn half_year() -> Vec<Entry> {
    (6..=11)
        .map(|month| Entry {
            merchant_category: Some("5411".to_owned()),
            counterparty: None,
            ..entry(month, 100_000, &format!("2026-{month:02}-01"))
        })
        .collect()
}

fn holding(holding: Holding, minor: i64) -> OwnAccount {
    OwnAccount {
        holding,
        ..account(ACCOUNT, minor)
    }
}

async fn summary(world: &World) -> Value {
    let request = json!({ "year": 2026 });
    world.ask("GetYearSummary", 1, request).await.unwrap()
}

// Verifies: INS-060.
#[tokio::test(flavor = "multi_thread")]
async fn the_year_is_summed_and_saved_months_come_only_from_whole_figures() {
    let world = World::new().await;
    world.synced(half_year()).await;
    world.others.said().accounts = Some(vec![
        holding(Holding::Wallet, 50_000),
        holding(Holding::Savings, 100_000),
        holding(Holding::Other, 9_000_000),
    ]);
    let answer = summary(&world).await;
    assert_eq!(answer["totals"][0]["spending"]["minorUnits"], "600000");
    assert_eq!(answer["months"].as_array().unwrap().len(), 6);
    assert_eq!(answer["months"][0]["month"], "2026-06-01");
    assert_eq!(answer["months"][0]["categories"][0]["category"], "food");
    // 1,500.00 over a mean month of 1,000.00.
    assert_eq!(answer["savedMonthsTenths"], 15);
    // A balance that cannot be read gives no figure.
    let mut unread = holding(Holding::Savings, 0);
    unread.balance = None;
    world.others.said().accounts = Some(vec![unread]);
    assert_eq!(summary(&world).await["savedMonthsTenths"], Value::Null);
    world.others.said().accounts = None;
    assert_eq!(summary(&world).await["savedMonthsTenths"], Value::Null);
    let request = json!({ "year": 2028 });
    let done = world.ask("GetYearSummary", 1, request).await;
    assert_eq!(done, Err("WLT-0002".to_owned()));
}

fn tip_rules() -> TipRules {
    TipRules {
        rules: vec![
            TipRule {
                code: "tip.budget_groceries".to_owned(),
                kind: TipKind::BudgetFor {
                    category: "food".to_owned(),
                    share_percent: 30,
                },
            },
            TipRule {
                code: "tip.recurring".to_owned(),
                kind: TipKind::ManyRecurring { at_least: 1 },
            },
        ],
    }
}

// Verifies: INS-061, INS-062.
#[tokio::test(flavor = "multi_thread")]
async fn one_new_tip_a_week_from_the_rules() {
    let world = World::new().await.changed(|s| s.tip_rules = tip_rules());
    world.synced(Vec::new()).await;
    let subscription = |n: u32, day: &str| Entry {
        counterparty: Some(insights::Counterparty::Outside("stream".to_owned())),
        ..entry(100 + n, 900, day)
    };
    let mut history = half_year();
    history.extend([
        subscription(1, "2026-10-03"),
        subscription(2, "2026-11-03"),
        subscription(3, "2026-12-03"),
    ]);
    world.synced(history).await;
    let mut context = world.context();
    world.others.said().accounts = Some(Vec::new());
    world.module.renew(&mut context, person()).await.unwrap();
    world.module.renew(&mut context, person()).await.unwrap();
    assert_eq!(
        summary(&world).await["tipCodes"],
        json!(["tip.budget_groceries"])
    );
    let soon = world.as_module(&format!(
        "INSERT INTO insight.tip (party_id, code, consent_no, shown_on)
         VALUES ('{PERSON}', 'tip.more', 0, '2026-12-20')"
    ));
    let said = soon.unwrap_err();
    assert!(said.contains("one new tip in seven days"), "{said}");
    world
        .clock
        .set(Instant::parse("2026-12-22T09:00:00.000Z").unwrap());
    world.module.renew(&mut context, person()).await.unwrap();
    assert_eq!(
        summary(&world).await["tipCodes"],
        json!(["tip.recurring", "tip.budget_groceries"])
    );
}

// Verifies: INS-061.
#[test]
fn a_rule_cannot_speak_of_investments_or_of_others() {
    let settings = |code: &str, category: &str| {
        let mut settings = insights::Settings::new(kit_money::Currency::parse("XAF").unwrap());
        settings.tip_rules.rules = vec![TipRule {
            code: code.to_owned(),
            kind: TipKind::BudgetFor {
                category: category.to_owned(),
                share_percent: 10,
            },
        }];
        settings.check()
    };
    assert_eq!(settings("tip.a", "food"), Ok(()));
    assert_eq!(
        settings("tip.a", "finance.savings"),
        Err("insight.tipRules")
    );
    assert_eq!(settings("tip.a", "invest"), Err("insight.tipRules"));
    assert_eq!(settings("Buy this", "food"), Err("insight.tipRules"));
}
