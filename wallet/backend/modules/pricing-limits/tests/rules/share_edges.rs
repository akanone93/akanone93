// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Commission at its edges: whose tax is kept, what is taken back, what a document may say.

use pricing_limits::{
    CheckedCommission, Code, CommissionBase, CommissionLine, CommissionPlan, CommissionRequest,
    CommissionRule, CommissionShares, Condition, CounterBook, Finding, GiveBack, PairSoFar, Payer,
    Period, Personal, Receiver, ReferenceRates, Refund, Tariff, TariffKind, Withheld, Withholding,
    commission, fees, take_back,
};
use serde_json::{Value, json};

use crate::support::{
    allowed, amounts, at, code, currency, facts, fee, finding, limit, movement, packs, ppm, rule,
    schedule, sent, units,
};

fn plan(base: CommissionBase, each: Vec<(Receiver, Tariff)>) -> CommissionPlan {
    CommissionPlan {
        code: code("commission"),
        version: 1,
        effective_from: at("2027-01-01T00:00:00.000Z"),
        rules: vec![CommissionRule {
            code: code("cash_in"),
            currency: currency("XOF"),
            when: Condition::always(),
            base,
            shares: CommissionShares::Each(each),
        }],
        withholding: Vec::new(),
        clawback: GiveBack::Proportion,
        same_pair_within: None,
    }
}

fn tax(name: &str, receiver: Receiver, share: i32) -> Withholding {
    Withholding {
        code: code(name),
        receiver,
        share: ppm(share),
        account: code("tax"),
    }
}

fn check(plan: CommissionPlan) -> Result<CheckedCommission, pricing_limits::PricingFault> {
    CheckedCommission::check(plan, &[allowed("cash_in", "XOF", (100, 1_000))])
}

fn lines(plan: CommissionPlan, amount: i64, charges: i64) -> Vec<CommissionLine> {
    let request = CommissionRequest {
        amount: sent("XOF", amount),
        charges: units("XOF", charges),
        facts: &facts("cash_in"),
        pair: None,
    };
    let earned = check(plan).unwrap().commission(&request).unwrap();
    earned.unwrap().lines
}

// Verifies: PRL-011.
#[test]
fn a_tax_is_kept_from_its_own_receiver_alone_and_never_as_a_line_of_zero() {
    let half = |receiver| (receiver, Tariff::share(ppm(100_000)));
    let mut both = plan(
        CommissionBase::Amount,
        vec![half(Receiver::Agent), half(Receiver::Partner)],
    );
    both.withholding = vec![
        tax("duty", Receiver::Agent, 200_000),
        tax("none", Receiver::Agent, 0),
    ];
    let found = lines(both, 1_000, 0);
    assert_eq!(found.len(), 2);
    let kept = |line: &CommissionLine| {
        let of = |tax: &Withheld| (tax.code.clone(), tax.amount);
        line.withheld.iter().map(of).collect::<Vec<_>>()
    };
    assert_eq!(kept(&found[0]), [(code("duty"), units("XOF", 20))]);
    assert_eq!(
        (found[0].gross, found[0].net),
        (units("XOF", 100), units("XOF", 80))
    );
    assert_eq!(found[1].withheld, []);
    assert_eq!(found[1].net, units("XOF", 100));
}

// Verifies: PRL-010.
#[test]
fn who_earns_nothing_has_no_line_and_charges_are_a_base_of_their_own() {
    let each = vec![
        (Receiver::Agent, Tariff::share(ppm(500_000))),
        (Receiver::Assistant, Tariff::fixed(0)),
    ];
    let found = lines(plan(CommissionBase::Charges, each), 1_000, 30);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].gross, units("XOF", 15));
}

// Verifies: PRL-012.
#[test]
fn a_part_of_a_refund_takes_back_net_and_tax_and_no_line_of_zero() {
    let mut taxed = plan(
        CommissionBase::Amount,
        vec![
            (Receiver::Agent, Tariff::fixed(100)),
            (Receiver::Partner, Tariff::fixed(1)),
        ],
    );
    taxed.withholding = vec![
        tax("duty", Receiver::Agent, 200_000),
        tax("little", Receiver::Agent, 10_000),
    ];
    let earned = lines(taxed, 1_000, 0);
    let back = |part| {
        let refund = Refund {
            before: units("XOF", 0),
            now: sent("XOF", part),
        };
        take_back(&earned, GiveBack::Proportion, sent("XOF", 1_000), &refund).unwrap()
    };
    // A tenth: 7.9 of the net rounds to 8, 2 of the tax, nothing of the tax of 1.
    let tenth = back(100);
    assert_eq!(tenth.len(), 1);
    assert_eq!(
        (tenth[0].receiver, tenth[0].net),
        (Receiver::Agent, units("XOF", 8))
    );
    assert_eq!(tenth[0].gross, units("XOF", 10));
    let kept: Vec<_> = tenth[0].withheld.iter().map(|tax| tax.amount).collect();
    assert_eq!(kept, [units("XOF", 2)]);
    assert_eq!(back(1_000), earned);
}

// Verifies: PRL-013.
#[test]
fn bands_are_checked_from_zero_where_several_movements_count_together() {
    let from_hundred = || {
        let band = pricing_limits::Band {
            from: 100,
            to: None,
            value: pricing_limits::BandValue::Fixed(1),
        };
        let tariff = Tariff {
            kind: TariffKind::Bands(vec![band]),
            minimum: None,
            maximum: None,
        };
        vec![(Receiver::Agent, tariff)]
    };
    assert!(check(plan(CommissionBase::Amount, from_hundred())).is_ok());
    let gap = finding(check(plan(CommissionBase::Charges, from_hundred())).map(drop));
    assert!(matches!(gap, Finding::Bands { .. }), "{gap}");
    let mut joined = plan(CommissionBase::Amount, from_hundred());
    joined.same_pair_within = Some(Period::Day);
    assert!(check(joined).is_err());
    let mut own = plan(
        CommissionBase::Amount,
        vec![(Receiver::Agent, Tariff::fixed(1))],
    );
    own.withholding = vec![
        tax("a", Receiver::Agent, 600_000),
        tax("b", Receiver::Partner, 600_000),
    ];
    assert!(
        check(own.clone()).is_ok(),
        "each receiver has the whole of his own"
    );
    own.withholding.push(tax("c", Receiver::Agent, 400_001));
    assert!(check(own).is_err());
}

// Verifies: PRL-013.
#[test]
fn a_pair_that_has_earned_more_already_loses_nothing() {
    let shares = CommissionShares::Divided {
        total: Tariff::fixed(5),
        parts: vec![(Receiver::Agent, ppm(1_000_000))],
    };
    let mut joined = plan(CommissionBase::Amount, Vec::new());
    joined.rules[0].shares = shares;
    joined.same_pair_within = Some(Period::Day);
    let request = CommissionRequest {
        amount: sent("XOF", 100),
        charges: units("XOF", 0),
        facts: &facts("cash_in"),
        pair: Some(PairSoFar {
            amount: units("XOF", 100),
            charges: units("XOF", 0),
            commission: units("XOF", 9),
        }),
    };
    let earned = check(joined)
        .unwrap()
        .commission(&request)
        .unwrap()
        .unwrap();
    assert_eq!((earned.total, earned.lines.len()), (units("XOF", 0), 0));
}

fn document(rule: &Value) -> Value {
    json!({"code": "standard", "version": 1, "effectiveFrom": "2027-01-01T00:00:00.000Z",
        "rules": [rule], "withholding": [], "clawback": "full"})
}

// Verifies: PRL-050.
#[test]
fn a_commission_is_one_total_with_parts_or_one_value_for_each_receiver() {
    let rule = |more: &Value| {
        let mut rule = json!({"code": "a", "currency": "XOF", "when": [], "base": "amount"});
        let own = rule.as_object_mut().unwrap();
        own.extend(more.as_object().unwrap().clone());
        commission(&document(&rule)).map(|mut plan| plan.rules.remove(0).shares)
    };
    let total = json!({"kind": "share", "share": 5_000});
    let parts = json!([{"receiver": "agent", "share": 1_000_000}]);
    let each = json!([{"receiver": "agent", "kind": "fixed", "amount": 7}]);
    let divided = CommissionShares::Divided {
        total: Tariff::share(ppm(5_000)),
        parts: vec![(Receiver::Agent, ppm(1_000_000))],
    };
    assert_eq!(rule(&json!({"total": total, "parts": parts})), Ok(divided));
    let own = CommissionShares::Each(vec![(Receiver::Agent, Tariff::fixed(7))]);
    assert_eq!(rule(&json!({"each": each})), Ok(own));
    assert!(rule(&json!({"total": total})).is_err() && rule(&json!({})).is_err());
    assert!(rule(&json!({"total": total, "parts": parts, "each": each})).is_err());
}

fn condition(when: &Value) -> Option<Condition> {
    let rule = json!({"code": "a", "currency": "XOF", "giveBack": "full", "when": [when],
        "charges": [{"code": "f", "kind": "fixed", "amount": 1,
            "payers": [{"payer": "source", "share": 1_000_000}]}]});
    let document = json!({"code": "standard", "version": 1, "rules": [rule],
        "effectiveFrom": "2027-01-01T00:00:00.000Z"});
    let mut read = fees(&document).ok()?;
    let Condition::All(mut tests) = read.rules.remove(0).when else {
        return None;
    };
    tests.pop()
}

// Verifies: PRL-050.
#[test]
fn a_test_of_a_document_names_one_side_at_least_and_never_turned() {
    let amount = |more: &Value| {
        let mut test = json!({"fact": "amount"});
        let own = test.as_object_mut().unwrap();
        own.extend(more.as_object().unwrap().clone());
        condition(&test)
    };
    let field = pricing_limits::NumberField::Amount;
    let between = |from, to| Some(Condition::Between(field, from, to));
    assert_eq!(amount(&json!({"from": 5})), between(Some(5), None));
    assert_eq!(amount(&json!({"to": 5})), between(None, Some(5)));
    assert_eq!(
        amount(&json!({"from": 5, "to": 5})),
        between(Some(5), Some(5))
    );
    assert_eq!(
        amount(&json!({"from": 5, "to": 6})),
        between(Some(5), Some(6))
    );
    assert_eq!(amount(&json!({"from": 6, "to": 5})), None);
    assert_eq!(amount(&json!({})), None);
    let without = condition(&json!({"fact": "channel", "notIn": ["app"]})).unwrap();
    let app = crate::support::is(pricing_limits::CodeField::Channel, &["app"]);
    assert_eq!(without, Condition::Not(Box::new(app)));
    assert_eq!(condition(&json!({"fact": "channel", "in": []})), None);
}

#[test]
fn a_document_holds_a_thousand_entries_and_not_one_more() {
    let with = |count: usize| {
        let mut all = document(&json!({}));
        let one = json!({"code": "t", "receiver": "agent", "share": 0, "account": "x"});
        all["rules"] = json!([]);
        all["withholding"] = Value::Array(vec![one; count]);
        commission(&all).is_ok()
    };
    assert!(with(1_000) && !with(1_001));
}

#[test]
fn a_name_has_at_most_64_signs_and_begins_with_a_letter_or_digit() {
    for good in ["a", "9", "a_b.c:d+e-f", &"a".repeat(64)] {
        let read = Code::parse(good).unwrap();
        assert_eq!(
            (read.to_string(), format!("{read:?}")),
            (good.to_owned(), good.to_owned())
        );
    }
    for bad in ["", "_a", "a b", "a/b", "ä", &"a".repeat(65)] {
        assert!(Code::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_rolling_day_forgets_a_receiver_exactly_a_day_after_the_latest_payment() {
    let two = pricing_limits::Limit {
        measure: pricing_limits::Measure::Receivers,
        currency: None,
        ..limit("receivers", Period::Rolling24h, 1)
    };
    let rules = crate::support::rules(vec![two], crate::support::empty_place());
    let (rates, none) = (ReferenceRates::default(), Personal::default());
    let mut book = CounterBook::default();
    let mut pay = |to: &str, time: &str| {
        let mut request = movement("p2p_transfer", units("XOF", 1), time);
        request.counterparty = Some(code(to));
        let taken = book.take(&rules, &rates, &request, [&none, &none], None);
        taken.unwrap().refusal.is_none()
    };
    assert!(pay("one", "2027-01-10T12:00:00.000Z"));
    assert!(!pay("two", "2027-01-11T11:59:59.999Z"));
    assert!(pay("two", "2027-01-11T12:00:00.000Z"));
    assert!(!pay("three", "2027-01-11T12:00:00.001Z"));
}

// Verifies: PRL-001.
#[test]
fn every_market_is_checked_for_itself() {
    let of = |name: &str| {
        let charges = vec![fee("f", Tariff::fixed(1), Payer::Source)];
        rule(name, name, amounts(0, 1_000), charges)
    };
    let products = |names: &[&str]| -> Vec<_> {
        let each = names
            .iter()
            .map(|name| allowed("p2p_transfer", name, (1, 1_000)));
        each.collect()
    };
    let check = |rules, names: &[&str]| {
        let home = packs(crate::support::empty_place());
        let checked = pricing_limits::CheckedFees::check(schedule(rules), &products(names), &home);
        checked.map(drop)
    };
    assert!(check(vec![of("XOF"), of("KWD")], &["XOF", "KWD"]).is_ok());
    let Finding::Gap(gap) = finding(check(vec![of("XOF")], &["XOF", "KWD"])) else {
        panic!("no gap")
    };
    assert_eq!(gap.amount.currency(), currency("KWD"));
}
