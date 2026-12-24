// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Commission: division, tax, reversal, and movements that were split.

use pricing_limits::{
    Band, BandValue, CheckedCommission, Commission, CommissionBase, CommissionPlan,
    CommissionRequest, CommissionRule, CommissionShares, Condition, Finding, GiveBack, PairSoFar,
    Period, Receiver, Refund, Tariff, TariffKind, Withholding, take_back,
};
use proptest::prelude::*;

use crate::support::{allowed, amounts, at, code, currency, facts, finding, ppm, sent, units};

fn plan(shares: CommissionShares) -> CommissionPlan {
    CommissionPlan {
        code: code("commission"),
        version: 1,
        effective_from: at("2027-01-01T00:00:00.000Z"),
        rules: vec![CommissionRule {
            code: code("cash_in"),
            currency: currency("XOF"),
            when: Condition::always(),
            base: CommissionBase::Amount,
            shares,
        }],
        withholding: Vec::new(),
        clawback: GiveBack::Full,
        same_pair_within: None,
    }
}

fn three(total: Tariff) -> CommissionShares {
    let parts = vec![
        (Receiver::Agent, ppm(500_000)),
        (Receiver::Assistant, ppm(300_000)),
        (Receiver::SuperAgent, ppm(200_000)),
    ];
    CommissionShares::Divided { total, parts }
}

fn check(plan: CommissionPlan) -> CheckedCommission {
    CheckedCommission::check(plan, &[allowed("cash_in", "XOF", (1, 1_000_000))]).unwrap()
}

fn earn(plan: &CheckedCommission, amount: i64, pair: Option<PairSoFar>) -> Commission {
    let facts = facts("cash_in");
    let request = CommissionRequest {
        amount: sent("XOF", amount),
        charges: units("XOF", 0),
        facts: &facts,
        pair,
    };
    plan.commission(&request).unwrap().unwrap()
}

fn gross(commission: &Commission) -> Vec<i64> {
    commission
        .lines
        .iter()
        .map(|line| line.gross.minor_units())
        .collect()
}

// Verifies: PRL-011.
// Example: PRL-011/a.
#[test]
fn seven_units_become_four_two_and_one() {
    let plan = check(plan(three(Tariff::fixed(7))));
    assert_eq!(gross(&earn(&plan, 100, None)), [4, 2, 1]);
}

// Verifies: PRL-011.
#[test]
fn shares_that_are_not_the_whole_and_two_equal_receivers_are_refused() {
    let refused = |shares| {
        let products = [allowed("cash_in", "XOF", (1, 1_000))];
        finding(CheckedCommission::check(plan(shares), &products).map(|_| ()))
    };
    let half = vec![(Receiver::Agent, ppm(500_000))];
    let half = CommissionShares::Divided {
        total: Tariff::fixed(1),
        parts: half,
    };
    assert_eq!(refused(half), Finding::Value(code("cash_in")));
    let same = vec![
        (Receiver::Agent, Tariff::fixed(1)),
        (Receiver::Agent, Tariff::fixed(1)),
    ];
    assert_eq!(
        refused(CommissionShares::Each(same)),
        Finding::Value(code("cash_in"))
    );
}

// Verifies: PRL-010.
#[test]
fn a_case_without_a_rule_earns_nothing() {
    let mut only_large = plan(three(Tariff::fixed(7)));
    only_large.rules[0].when = amounts(500, 1_000);
    let checked = check(only_large);
    let facts = facts("cash_in");
    let request = CommissionRequest {
        amount: sent("XOF", 499),
        charges: units("XOF", 0),
        facts: &facts,
        pair: None,
    };
    assert_eq!(checked.commission(&request), Ok(None));
}

/// 5 for a movement up to 1,000, 8 up to 5,000 and 20 above.
fn banded() -> Tariff {
    let band = |from, to, units| Band {
        from,
        to,
        value: BandValue::Fixed(units),
    };
    let bands = vec![
        band(0, Some(1_000), 5),
        band(1_001, Some(5_000), 8),
        band(5_001, None, 20),
    ];
    Tariff {
        kind: TariffKind::Bands(bands),
        minimum: None,
        maximum: None,
    }
}

/// Earns the commission of several movements of one pair, one after the other.
fn earn_in_parts(plan: &CheckedCommission, parts: &[i64]) -> i64 {
    let zero = units("XOF", 0);
    let mut pair = PairSoFar {
        amount: zero,
        charges: zero,
        commission: zero,
    };
    for part in parts {
        let commission = earn(plan, *part, Some(pair));
        pair.amount = pair.amount.checked_add(units("XOF", *part)).unwrap();
        pair.commission = pair.commission.checked_add(commission.total).unwrap();
    }
    pair.commission.minor_units()
}

// Verifies: PRL-013.
#[test]
fn a_movement_that_was_split_earns_as_much_as_one() {
    let mut joined = plan(three(banded()));
    joined.same_pair_within = Some(Period::Day);
    let checked = check(joined);
    assert_eq!(earn(&checked, 3_000, None).total, units("XOF", 8));
    assert_eq!(earn_in_parts(&checked, &[1_000, 1_000, 1_000]), 8);
    assert_eq!(earn_in_parts(&checked, &[1_000; 6]), 20);
}

// Verifies: PRL-013.
#[test]
fn only_one_total_can_be_joined_for_a_pair() {
    let mut each = plan(CommissionShares::Each(vec![(
        Receiver::Agent,
        Tariff::fixed(1),
    )]));
    each.same_pair_within = Some(Period::Day);
    let products = [allowed("cash_in", "XOF", (1, 1_000))];
    let found = finding(CheckedCommission::check(each, &products).map(|_| ()));
    assert_eq!(found, Finding::Value(code("cash_in")));
}

proptest! {
    // Verifies: PRL-011.
    #[test]
    fn net_and_withheld_are_always_the_whole_commission(
        amount in 1..1_000_000_i64,
        rate in 0..100_000_i32,
        cut in 0..=1_000_000_i32,
        first_tax in 0..=600_000_i32,
        second_tax in 0..=400_000_i32,
    ) {
        let mut taxed = plan(CommissionShares::Divided {
            total: Tariff::share(ppm(rate)),
            parts: vec![(Receiver::Agent, ppm(cut)), (Receiver::Partner, ppm(1_000_000 - cut))],
        });
        let tax = |name: &str, share| Withholding {
            code: code(name), receiver: Receiver::Agent, share: ppm(share), account: code(name),
        };
        taxed.withholding = vec![tax("one", first_tax), tax("two", second_tax)];
        let commission = earn(&check(taxed), amount, None);
        let mut sum = 0;
        for line in &commission.lines {
            let withheld: i64 = line.withheld.iter().map(|tax| tax.amount.minor_units()).sum();
            prop_assert!(line.net.minor_units() >= 0);
            prop_assert_eq!(line.net.minor_units() + withheld, line.gross.minor_units());
            sum += line.gross.minor_units();
        }
        prop_assert_eq!(sum, commission.total.minor_units());
        let expected = units("XOF", amount).percentage(ppm(rate)).unwrap();
        prop_assert_eq!(commission.total, expected);
    }

    // Verifies: PRL-012.
    #[test]
    fn refunds_in_parts_take_back_exactly_the_commission(
        amount in 1..1_000_000_i64, total in 0..10_000_i64, first in 0..1_000_000_i64,
    ) {
        let mut plan = plan(three(Tariff::fixed(total)));
        plan.clawback = GiveBack::Proportion;
        plan.withholding = vec![Withholding {
            code: code("tax"), receiver: Receiver::Agent, share: ppm(100_000), account: code("tax"),
        }];
        let commission = earn(&check(plan), amount, None);
        let first = first % (amount + 1);
        let mut taken = 0;
        for (before, now) in [(0, first), (first, amount - first)] {
            if now == 0 {
                continue;
            }
            let refund = Refund { before: units("XOF", before), now: sent("XOF", now) };
            let lines = take_back(&commission.lines, GiveBack::Proportion, sent("XOF", amount), &refund);
            taken += lines.unwrap().iter().map(|line| line.gross.minor_units()).sum::<i64>();
        }
        prop_assert_eq!(taken, commission.total.minor_units());
    }

    // Verifies: PRL-013.
    #[test]
    fn splitting_never_earns_more(parts in proptest::collection::vec(1..3_000_i64, 1..8)) {
        let mut joined = plan(three(banded()));
        joined.same_pair_within = Some(Period::Day);
        let checked = check(joined);
        let whole = earn(&checked, parts.iter().sum(), None).total.minor_units();
        prop_assert_eq!(earn_in_parts(&checked, &parts), whole);
    }
}
