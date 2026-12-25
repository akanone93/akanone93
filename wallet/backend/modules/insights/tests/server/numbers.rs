// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Every sum against a second, slow and plain calculation over generated entries.

use std::collections::BTreeMap;

use insights::{Direction, Entry, EntryKind, EntryState, Synced};
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::others::{entry, entry_id};
use crate::world::{World, person};

const DAYS: &[&str] = &[
    "2023-12-31",
    "2024-01-01",
    "2024-02-28",
    "2024-02-29",
    "2024-03-01",
    "2024-12-31",
    "2025-01-01",
    "2025-02-28",
    "2025-12-31",
    "2026-01-01",
    "2026-09-30",
    "2026-10-01",
    "2026-10-31",
    "2026-11-01",
    "2026-11-30",
    "2026-12-01",
    "2026-12-15",
];
const MONTHS: &[&str] = &[
    "2024-02", "2024-03", "2024-12", "2025-01", "2025-12", "2026-01", "2026-11", "2026-12",
];

/// The same numbers on every run.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) % n
    }
    fn of<T: Copy>(&mut self, from: &[T]) -> T {
        from[usize::try_from(self.below(u64::try_from(from.len()).unwrap())).unwrap()]
    }
}

fn money(currency: &str, minor: i64) -> Money {
    Money::new(Currency::parse(currency).unwrap(), minor)
}

/// Purchases, pending and failed ones, refunds and reversals of refunds; then the same entries
/// again, later states first or last.
fn history(seed: u64) -> Vec<Entry> {
    let mut dice = Dice(seed);
    let mut made: Vec<Entry> = Vec::new();
    for n in 1..=160_u32 {
        let currency = dice.of(&["XAF", "XAF", "EUR", "KWD"]);
        let amount = 1 + i64::try_from(dice.below(1_000_000)).unwrap();
        let mut one = entry(n, amount, dice.of(DAYS));
        one.amount = money(currency, amount);
        if dice.below(5) == 0 {
            one.direction = Direction::In;
        }
        one.state = dice.of(&[
            EntryState::Completed,
            EntryState::Completed,
            EntryState::Completed,
            EntryState::Pending,
            EntryState::Failed,
        ]);
        // A refund of an earlier entry, or the reversal of a refund.
        if n > 20 && dice.below(3) == 0 {
            let of =
                &made[usize::try_from(dice.below(u64::try_from(made.len()).unwrap())).unwrap()];
            let reversal = matches!(of.kind, EntryKind::Undo { .. });
            one.kind = EntryKind::Undo {
                original: of.id.clone(),
            };
            one.direction = match of.direction {
                Direction::In => Direction::Out,
                Direction::Out => Direction::In,
            };
            let part = if reversal || dice.below(2) == 0 {
                of.amount.minor_units()
            } else {
                1 + of.amount.minor_units() / 3
            };
            one.amount = money(of.amount.currency().code(), part);
        }
        made.push(one);
    }
    let mut told = Vec::new();
    for one in &made {
        // First seen pending, with a figure that is not yet final.
        if dice.below(4) == 0 {
            let mut early = one.clone();
            early.state = EntryState::Pending;
            told.push(early);
        }
        told.push(one.clone());
        if dice.below(6) == 0 {
            told.push(one.clone());
        }
    }
    for at in (1..told.len()).rev() {
        told.swap(
            at,
            usize::try_from(dice.below(u64::try_from(at).unwrap() + 1)).unwrap(),
        );
    }
    told
}

fn rank(state: EntryState) -> u8 {
    match state {
        EntryState::Pending => 1,
        EntryState::Completed => 2,
        EntryState::Failed => 3,
    }
}

/// (month, currency, `in` or `out`) to the sum, by looking at everything for everything.
fn second(told: &[Entry]) -> BTreeMap<(String, String, bool), i128> {
    let mut last: BTreeMap<&str, &Entry> = BTreeMap::new();
    for one in told {
        let kept = last.entry(&one.id).or_insert(one);
        if rank(one.state) > rank(kept.state) {
            *kept = one;
        }
    }
    let undoes = |of: &Entry| -> Vec<&Entry> {
        last.values()
            .copied()
            .filter(|u| {
                u.state == EntryState::Completed
                    && u.amount.currency() == of.amount.currency()
                    && u.direction != of.direction
                    && matches!(&u.kind, EntryKind::Undo { original } if *original == of.id)
            })
            .collect()
    };
    let mut sums = BTreeMap::new();
    for one in last.values() {
        if one.state != EntryState::Completed || one.kind != EntryKind::Plain {
            continue;
        }
        let amount = i128::from(one.amount.minor_units());
        let mut back = 0_i128;
        for refund in undoes(one) {
            let taken: i128 = undoes(refund)
                .iter()
                .map(|r| i128::from(r.amount.minor_units()))
                .sum();
            back += (i128::from(refund.amount.minor_units()) - taken).max(0);
        }
        let day = one.booked_on.to_string();
        let way = one.direction == Direction::In;
        let key = (
            day[..7].to_owned(),
            one.amount.currency().code().to_owned(),
            way,
        );
        *sums.entry(key).or_insert(0) += amount - back.min(amount);
    }
    sums
}

fn minor(value: &Value) -> i128 {
    value["minorUnits"]
        .as_str()
        .map_or(0, |t| t.parse().unwrap())
}

fn code(value: &Value) -> String {
    value["currencyCode"].as_str().unwrap().to_owned()
}

/// The totals of a month or a year as the module answers them.
fn totals(list: &Value, month: &str, into: &mut BTreeMap<(String, String, bool), i128>) {
    for of in list.as_array().into_iter().flatten() {
        for (field, way) in [("spending", false), ("income", true)] {
            let key = (month.to_owned(), code(&of[field]), way);
            *into.entry(key).or_insert(0) += minor(&of[field]);
        }
    }
}

fn nonzero(
    mut sums: BTreeMap<(String, String, bool), i128>,
) -> BTreeMap<(String, String, bool), i128> {
    sums.retain(|_, sum| *sum != 0);
    sums
}

// Verifies: INS-011, INS-017, INS-020, INS-022, INS-030, INS-060.
#[tokio::test(flavor = "multi_thread")]
async fn month_views_year_summary_and_budgets_agree_with_a_plain_second_sum() {
    for seed in [1, 7] {
        let world = World::new().await;
        world.synced(Vec::new()).await;
        world
            .ask("SetBudget", 1, crate::budgets::budget("total", 1_000))
            .await
            .unwrap();
        let told = history(seed);
        world.synced(told.clone()).await;
        let expected = second(&told);
        let mut key = 10;
        for month in MONTHS {
            let request = json!({ "month": format!("{month}-01") });
            let answer = world.ask("GetSpending", key, request).await.unwrap();
            key += 1;
            let mut shown = BTreeMap::new();
            totals(&answer["currencies"], month, &mut shown);
            let mut wanted = expected.clone();
            wanted.retain(|k, _| k.0 == *month);
            assert_eq!(nonzero(shown), nonzero(wanted), "{seed} {month}");
        }
        for year in [2024, 2025, 2026] {
            let answer = world
                .ask("GetYearSummary", key, json!({ "year": year }))
                .await
                .unwrap();
            key += 1;
            let mut shown = BTreeMap::new();
            totals(&answer["totals"], "year", &mut shown);
            let mut wanted = BTreeMap::new();
            for ((month, currency, way), sum) in &expected {
                if month.starts_with(&year.to_string()) {
                    let of = ("year".to_owned(), currency.clone(), *way);
                    *wanted.entry(of).or_insert(0) += sum;
                }
            }
            assert_eq!(nonzero(shown), nonzero(wanted), "{seed} {year}");
        }
        // The counts of the staff figures, kept by the database, against a count of everything.
        let kept = "SELECT total || ':' || corrected FROM insight.tally";
        let counted = "SELECT count(*) || ':' || count(*) FILTER (WHERE source = 'customer')
             FROM insight.entry";
        let one = world.one(
            "SELECT entry_id FROM insight.entry WHERE kind = 'plain'
             AND direction = 'out' ORDER BY entry_id LIMIT 1",
        );
        let request = json!({ "entryId": one, "category": "food.drinks", "etag": "1",
            "allOfReceiver": true });
        world.ask("SetCategory", 2, request).await.unwrap();
        assert_eq!(world.one(kept), world.one(counted), "{seed}");
        world.one(
            "BEGIN; SELECT kit.open_cause('by-hand', sha256('a'), 'insight.Test',
             '\\x00000000000000000000000000000001', sha256('b'), 'stf_1', NULL, NULL);
             SELECT insight.rebuild(party_id, consent_no) FROM insight.status; COMMIT",
        );
        assert_eq!(world.one(kept), world.one(counted), "{seed}");
        world.synced(Vec::new()).await;
        assert_eq!(world.one(kept), world.one(counted), "{seed}");
        let budgets = world.ask("ListBudgets", key, json!({})).await.unwrap();
        let month = ("2026-12".to_owned(), "XAF".to_owned(), false);
        assert_eq!(
            minor(&budgets["budgets"][0]["spent"]),
            expected.get(&month).copied().unwrap_or(0),
            "{seed}"
        );
    }
}

// Verifies: INS-020, INS-022.
#[tokio::test(flavor = "multi_thread")]
async fn a_sum_that_does_not_fit_is_not_shown() {
    let world = World::new().await;
    world
        .synced(vec![
            entry(1, i64::MAX, "2026-12-01"),
            entry(2, i64::MAX, "2026-12-02"),
        ])
        .await;
    for (name, request) in [
        ("GetSpending", json!({})),
        ("GetYearSummary", json!({ "year": 2026 })),
    ] {
        let done = world.ask(name, 1, request).await;
        assert!(done.is_err(), "{name}: {done:?}");
    }
}

// Verifies: INS-030, INS-031, INS-070.
#[tokio::test(flavor = "multi_thread")]
async fn while_the_history_is_read_again_no_budget_shows_or_warns_half_a_sum() {
    let world = World::new().await;
    world.synced(Vec::new()).await;
    world
        .ask("SetBudget", 1, crate::budgets::budget("total", 100))
        .await
        .unwrap();
    let id = world.one("SELECT id FROM insight.budget");
    // 90 spent and 90 refunded, on pages of their own.
    let mut refund = entry(2, 90, "2026-12-03");
    refund.direction = Direction::In;
    refund.kind = EntryKind::Undo {
        original: entry_id(1),
    };
    let world = world.changed(|s| s.page_size = 1);
    world
        .others
        .said()
        .history
        .extend([entry(1, 90, "2026-12-02"), refund]);
    world.one(
        "ALTER TABLE insight.status DISABLE TRIGGER USER;
         UPDATE insight.status SET state = 'building';
         ALTER TABLE insight.status ENABLE TRIGGER USER",
    );
    let mut context = world.context();
    let done = world.module.sync(&mut context, person(), 1).await.unwrap();
    assert_eq!(done, Synced::More);
    for (name, request) in [
        ("SetBudget", crate::budgets::budget("food", 500)),
        ("DeleteBudget", json!({ "budgetId": id, "etag": "1" })),
    ] {
        let said = world.ask(name, 2, request).await;
        assert_eq!(said, Err("WLT-2351".to_owned()), "{name}");
    }
    assert_eq!(world.events("budgetReached"), "0");
    let done = world.module.sync(&mut context, person(), 5).await.unwrap();
    assert_eq!(done, Synced::Complete);
    assert_eq!(world.events("budgetReached"), "0");
}
