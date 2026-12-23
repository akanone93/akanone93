// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Limits without a database: matching, the strictest one, periods, hours, and the country pack.

use std::collections::BTreeMap;

use pricing_limits::{
    Calendar, CodeField, Condition, CounterBook, DayWindow, Effect, Finding, Group, Limit,
    LimitHours, LimitRules, LimitSet, LocalZone, Measure, MidRate, NumberField, Owner, Packs,
    Period, Personal, PlaceMark, PlaceRules, PricingError, PricingRefusal, Reached, ReferenceRates,
    Scope, Side,
};
use proptest::prelude::*;

use crate::support::{
    allowed, at, code, codes, currency, empty_place, finding, is, limit, limit_set, movement,
    packs, rules, units,
};

struct Bank {
    rules: LimitRules,
    rates: ReferenceRates,
    book: CounterBook,
    personal: Personal,
}

impl Bank {
    fn new(limits: Vec<Limit>) -> Self {
        Self {
            rules: rules(limits, empty_place()),
            rates: ReferenceRates::default(),
            book: CounterBook::default(),
            personal: Personal::default(),
        }
    }

    fn send(&mut self, amount: i64, time: &str) -> Result<(), Reached> {
        self.take(&movement("p2p_transfer", units("XOF", amount), time))
    }

    fn take(&mut self, request: &pricing_limits::LimitRequest) -> Result<(), Reached> {
        let personal = [&self.personal, &Personal::default()];
        let verdict = self
            .book
            .take(&self.rules, &self.rates, request, personal, None)
            .unwrap();
        verdict
            .refusal
            .map_or(Ok(()), |refusal| Err(refusal.reached))
    }
}

const NOON: &str = "2027-01-10T12:00:00.000Z";

// Verifies: PRL-037.
// Example: PRL-037/a.
#[test]
fn a_refusal_names_what_is_left_and_when_the_period_ends() {
    let mut bank = Bank::new(vec![limit("day", Period::Day, 5_000)]);
    assert_eq!(bank.send(4_800, NOON), Ok(()));
    // Midnight in Testland, which is 5 hours and 45 minutes ahead in January.
    let resets_at = at("2027-01-10T18:15:00.000Z");
    let refused = Reached::Amount {
        remaining: units("XOF", 200),
        resets_at,
    };
    assert_eq!(bank.send(500, NOON), Err(refused));
    assert_eq!(bank.send(500, "2027-01-10T18:14:59.999Z"), Err(refused));
    assert_eq!(bank.send(500, "2027-01-10T18:15:00.000Z"), Ok(()));
}

// Verifies: PRL-037.
#[test]
fn a_rolling_period_frees_what_is_oldest_first() {
    let mut bank = Bank::new(vec![limit("rolling", Period::Rolling24h, 1_000)]);
    assert_eq!(bank.send(600, "2027-01-10T08:00:00.000Z"), Ok(()));
    assert_eq!(bank.send(400, "2027-01-10T20:00:00.000Z"), Ok(()));
    let resets_at = at("2027-01-11T08:00:00.000Z");
    let refused = Reached::Amount {
        remaining: units("XOF", 0),
        resets_at,
    };
    assert_eq!(bank.send(1, "2027-01-11T07:59:59.999Z"), Err(refused));
    assert_eq!(bank.send(600, "2027-01-11T08:00:00.000Z"), Ok(()));
}

// Verifies: PRL-030.
#[test]
fn the_strictest_limit_decides_and_the_source_comes_first() {
    let receiver = Limit {
        side: Side::Receiver,
        ..limit("receiver_day", Period::Day, 10)
    };
    let mut bank = Bank::new(vec![
        limit("payment", Period::Movement, 900),
        limit("day", Period::Day, 500),
        limit("month", Period::Month, 700),
        receiver,
    ]);
    let Err(Reached::Amount { remaining, .. }) = bank.send(1_000, NOON) else {
        panic!("refused")
    };
    assert_eq!(remaining, units("XOF", 500));
    assert_eq!(bank.send(100, NOON), Err(Reached::Receiver));
    assert_eq!(bank.send(10, NOON), Ok(()));
}

// Verifies: PRL-034.
#[test]
fn a_sender_learns_nothing_about_the_receiver() {
    let balance = Limit {
        measure: Measure::Balance,
        scope: Scope::Wallet,
        side: Side::Receiver,
        ..limit("balance", Period::Always, 100)
    };
    let mut bank = Bank::new(vec![balance]);
    let mut request = movement("p2p_transfer", units("XOF", 101), NOON);
    assert_eq!(bank.take(&request), Err(Reached::Receiver));
    request.receiver_approves = true;
    assert_eq!(bank.take(&request), Err(Reached::OwnBalance));
}

// Verifies: PRL-030.
#[test]
fn numbers_of_movements_and_of_receivers_are_counted() {
    let count = Limit {
        measure: Measure::Count,
        currency: None,
        ..limit("count", Period::Day, 3)
    };
    let receivers = Limit {
        measure: Measure::Receivers,
        ..count.clone()
    };
    let receivers = Limit {
        code: code("receivers"),
        maximum: Some(2),
        ..receivers
    };
    let mut bank = Bank::new(vec![count, receivers]);
    let mut send = |receiver: &str| {
        let mut request = movement("p2p_transfer", units("XOF", 1), NOON);
        request.counterparty = Some(code(receiver));
        bank.take(&request)
    };
    let resets_at = at("2027-01-10T18:15:00.000Z");
    assert_eq!((send("one"), send("two")), (Ok(()), Ok(())));
    assert_eq!(
        send("three"),
        Err(Reached::Count {
            allowed: 2,
            resets_at
        })
    );
    assert_eq!(send("one"), Ok(()));
    assert_eq!(
        send("one"),
        Err(Reached::Count {
            allowed: 3,
            resets_at
        })
    );
}

// Verifies: PRL-035.
#[test]
fn another_currency_counts_with_the_reference_rate_and_never_without_one() {
    let mut bank = Bank::new(vec![limit("day", Period::Day, 2_000)]);
    let mut request = movement("p2p_transfer", units("KWD", 1_000), NOON);
    let none = PricingError::Refused(PricingRefusal::RateNotAvailable);
    let take = |bank: &mut Bank, request| {
        let nobody = Personal::default();
        bank.book
            .take(&bank.rules, &bank.rates, request, [&nobody, &nobody], None)
    };
    assert_eq!(take(&mut bank, &request).unwrap_err(), none);
    let rate = MidRate::parse(currency("KWD"), currency("XOF"), "1900.4").unwrap();
    bank.rates = ReferenceRates::new(vec![rate]);
    assert_eq!(bank.take(&request), Ok(()));
    request.sent = units("KWD", 53).require_positive().unwrap();
    let Err(Reached::Amount { remaining, .. }) = bank.take(&request) else {
        panic!("refused")
    };
    assert_eq!(remaining, units("XOF", 100));
}

// XT-14.
// Verifies: PRL-038.
#[test]
fn reduced_limits_are_ordinary_limits_with_conditions() {
    let younger = |field, hours: i64| Condition::Between(field, None, Some(hours - 1));
    let reduced = |name: &str, when, maximum| Limit {
        when,
        ..limit(name, Period::Movement, maximum)
    };
    let mut bank = Bank::new(vec![
        reduced(
            "new_device",
            younger(NumberField::DeviceAgeHours, 36),
            1_000,
        ),
        reduced(
            "recovery",
            younger(NumberField::SecurityEventHours, 72),
            500,
        ),
        reduced("ussd", is(CodeField::Channel, &["ussd"]), 300),
        reduced("al1", is(CodeField::Assurance, &["AL1"]), 200),
        reduced("young", younger(NumberField::RelationAgeHours, 240), 100),
    ]);
    let old = movement("p2p_transfer", units("XOF", 5_000), NOON);
    assert_eq!(bank.take(&old), Ok(()));
    let mut largest = |change: fn(pricing_limits::Facts) -> pricing_limits::Facts| {
        let mut request = old.clone();
        let side = request.source.as_mut().unwrap();
        side.facts = change(side.facts.clone());
        match bank.take(&request) {
            Err(Reached::Payment { largest }) => largest.minor_units(),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(
        largest(|facts| facts.with_number(NumberField::DeviceAgeHours, 35)),
        1_000
    );
    assert_eq!(
        largest(|facts| facts.with_number(NumberField::SecurityEventHours, 71)),
        500
    );
    assert_eq!(
        largest(|facts| facts.with(CodeField::Channel, code("ussd"))),
        300
    );
    assert_eq!(
        largest(|facts| facts.with(CodeField::Assurance, code("AL1"))),
        200
    );
    assert_eq!(
        largest(|facts| facts.with_number(NumberField::RelationAgeHours, 239)),
        100
    );
    assert_eq!(
        largest(|_| pricing_limits::Facts::default()),
        100,
        "unknown is never lenient"
    );
}

// Verifies: PRL-030.
#[test]
fn above_some_limits_a_stronger_approval_is_enough() {
    let approve = Limit {
        effect: Effect::ApproveMore,
        ..limit("day", Period::Day, 100)
    };
    let bank = Bank::new(vec![approve]);
    let mut request = movement("p2p_transfer", units("XOF", 101), NOON);
    let nobody = Personal::default();
    let ask = |request: &_| {
        let mut book = CounterBook::default();
        book.take(&bank.rules, &bank.rates, request, [&nobody, &nobody], None)
            .unwrap()
    };
    let verdict = ask(&request);
    assert_eq!(verdict.refusal, None);
    assert_eq!(verdict.demands[0].effect, Effect::ApproveMore);
    assert_eq!(verdict.events(&request.movement_type)[0].limit, code("day"));
    request.fulfilled.insert(Effect::ApproveMore);
    assert_eq!(ask(&request).demands, []);
}

fn country(limits: Vec<Limit>) -> PlaceRules {
    let limits = limits
        .into_iter()
        .map(|limit| {
            (
                PlaceMark::Customer,
                Limit {
                    owner: Owner::Country,
                    ..limit
                },
            )
        })
        .collect();
    PlaceRules {
        limits,
        ..empty_place()
    }
}

fn check(own: Vec<Limit>, home: PlaceRules) -> Result<LimitRules, PricingError> {
    let calendar = Calendar::new(home.zone.clone(), 1).unwrap();
    let products = [allowed("p2p_transfer", "XOF", (1, 1_000_000))];
    LimitRules::check(limit_set(own), &products, packs(home), calendar)
}

// Verifies: PRL-031.
#[test]
fn nothing_is_less_strict_than_the_country_pack() {
    let level = |level: &str| is(CodeField::Level, &[level]);
    let of_country = Limit {
        when: level("level1"),
        ..limit("country_day", Period::Day, 15_000)
    };
    let refusal = |own| finding(check(vec![own], country(vec![of_country.clone()])).map(|_| ()));
    let own = |when, maximum| Limit {
        when,
        maximum,
        ..limit("own_day", Period::Day, 0)
    };
    let accepted = check(
        vec![
            own(level("level1"), Some(15_000)),
            Limit {
                code: code("own_2"),
                ..own(level("level2"), None)
            },
        ],
        country(vec![of_country.clone()]),
    );
    assert!(accepted.is_ok());
    let Finding::AboveCountry {
        limit,
        country,
        facts,
    } = refusal(own(Condition::always(), Some(15_001)))
    else {
        panic!("refused")
    };
    assert_eq!((limit, country), (code("own_day"), code("country_day")));
    assert_eq!(facts.code(CodeField::Level), Some(&code("level1")));
    assert!(matches!(
        refusal(own(level("level1"), None)),
        Finding::AboveCountry { .. }
    ));
}

// Verifies: PRL-031.
#[test]
fn a_limit_of_the_pack_applies_also_beside_a_stricter_group() {
    let group = |types: &[&str]| Group {
        code: code("group"),
        movement_types: Some(codes(types)),
    };
    let of_country = Limit {
        group: group(&["p2p_transfer", "cash_out"]),
        ..limit("c", Period::Day, 100)
    };
    let own = Limit {
        group: group(&["p2p_transfer"]),
        ..limit("own", Period::Day, 101)
    };
    let found = finding(check(vec![own.clone()], country(vec![of_country.clone()])).map(|_| ()));
    assert!(matches!(found, Finding::AboveCountry { .. }), "{found}");
    let wider = Limit {
        group: group(&["p2p_transfer", "cash_out", "bill"]),
        ..own
    };
    assert!(check(vec![wider], country(vec![of_country])).is_ok());
}

// Verifies: PRL-031.
#[test]
fn impossible_limits_are_refused() {
    let refused = |own: Limit| finding(check(vec![own], empty_place()).map(|_| ()));
    let good = || limit("own", Period::Day, 10);
    let bad = [
        Limit {
            currency: None,
            ..good()
        },
        Limit {
            measure: Measure::Count,
            ..good()
        },
        Limit {
            measure: Measure::Count,
            currency: None,
            period: Period::Always,
            ..good()
        },
        Limit {
            minimum: Some(5),
            ..good()
        },
        Limit {
            owner: Owner::Country,
            ..good()
        },
        Limit {
            code: code("own:p2p"),
            ..good()
        },
        Limit {
            maximum: Some(-1),
            ..good()
        },
    ];
    for limit in bad {
        assert!(matches!(refused(limit), Finding::Value(_)));
    }
}

/// Unionland: 1,000.00 for each night from 20:00 to 06:00; the customer may begin at 22:00.
fn night() -> Limit {
    Limit {
        currency: Some(currency("USD")),
        hours: Some(LimitHours {
            hours: DayWindow::new(20 * 60, 6 * 60).unwrap(),
            choices: vec![DayWindow::new(22 * 60, 6 * 60).unwrap()],
        }),
        ..limit("night", Period::Day, 100_000)
    }
}

fn union_bank() -> Bank {
    let zone = |rule| LocalZone::with_rule(rule).unwrap();
    let place = |rule| PlaceRules {
        zone: zone(rule),
        ..country(vec![night()])
    };
    let places = BTreeMap::from([
        (code("XU-A"), place("<-05>5<-04>,M10.1.0/0,M4.1.0/0")),
        (code("XU-B"), place("<-08>8<-07>,M10.1.0/0,M4.1.0/0")),
    ]);
    let packs = Packs::new(code("XU-A"), places).unwrap();
    let calendar = Calendar::new(zone("<-05>5<-04>,M10.1.0/0,M4.1.0/0"), 7).unwrap();
    let set = LimitSet {
        own_currency: currency("USD"),
        ..limit_set(Vec::new())
    };
    let products = [allowed("p2p_transfer", "USD", (1, 100_000_000))];
    Bank {
        rules: LimitRules::check(set, &products, packs, calendar).unwrap(),
        rates: ReferenceRates::default(),
        book: CounterBook::default(),
        personal: Personal::default(),
    }
}

fn send_from(bank: &mut Bank, place: &str, amount: i64, time: &str) -> Result<(), Reached> {
    let mut request = movement("p2p_transfer", units("USD", amount), time);
    request.source.as_mut().unwrap().places.customer = Some(code(place));
    request.receiver = None;
    bank.take(&request)
}

// XU-09.
// Verifies: PRL-054.
#[test]
fn a_night_is_that_of_the_place_of_the_customer() {
    let mut bank = union_bank();
    // In January 20:00 in B is 03:00 the next day in universal time, when it is 23:00 in A.
    let mut in_b = |amount, time| send_from(&mut bank, "XU-B", amount, time);
    assert_eq!(in_b(500_000, "2027-01-11T02:59:59.999Z"), Ok(()));
    assert_eq!(in_b(100_000, "2027-01-11T03:00:00.000Z"), Ok(()));
    let resets_at = at("2027-01-11T13:00:00.000Z");
    let refused = Reached::Amount {
        remaining: units("USD", 0),
        resets_at,
    };
    assert_eq!(in_b(1, "2027-01-11T12:59:59.999Z"), Err(refused));
    assert_eq!(in_b(500_000, "2027-01-11T13:00:00.000Z"), Ok(()));
}

// XU-10.
// Verifies: PRL-054.
#[test]
fn other_hours_never_open_a_second_allowance_for_the_same_night() {
    let mut bank = union_bank();
    let mut night = |time| send_from(&mut bank, "XU-A", 60_000, time);
    assert_eq!(night("2027-01-11T00:30:00.000Z"), Ok(()));
    bank.personal.hours = vec![(code("night"), DayWindow::new(22 * 60, 6 * 60).unwrap())];
    let mut night = |time| send_from(&mut bank, "XU-A", 60_000, time);
    assert_eq!(
        night("2027-01-11T01:59:00.000Z"),
        Ok(()),
        "21:59 is outside the chosen hours"
    );
    assert!(
        night("2027-01-11T02:00:00.000Z").is_err(),
        "the first movement still counts"
    );
}

proptest! {
    // Verifies: PRL-030, PRL-033.
    #[test]
    fn no_limit_is_ever_exceeded_and_nothing_is_refused_that_fits(
        movements in proptest::collection::vec((1..400_i64, 0..200_i64), 1..40),
        day in 100..2_000_i64,
        rolling in 100..2_000_i64,
        payment in 50..400_i64,
    ) {
        let limits = vec![
            limit("day", Period::Day, day),
            limit("rolling", Period::Rolling24h, rolling),
            limit("payment", Period::Movement, payment),
        ];
        let mut bank = Bank::new(limits);
        let start = at("2027-01-10T00:00:00.000Z").unix_millis();
        // Midnight in Testland is 18:15 in universal time.
        let day_of = |ms: i64| (ms + 20_700_000).div_euclid(86_400_000);
        let mut accepted: Vec<(i64, i64)> = Vec::new();
        let mut now = start;
        for (amount, minutes) in movements {
            now += minutes * 60_000;
            let in_day: i64 = accepted.iter().filter(|(at, _)| day_of(*at) == day_of(now)).map(|(_, value)| value).sum();
            let in_rolling: i64 = accepted.iter().filter(|(at, _)| *at > now - 86_400_000).map(|(_, value)| value).sum();
            let fits = in_day + amount <= day && in_rolling + amount <= rolling && amount <= payment;
            let time = kit_ids::Instant::from_unix_millis(now).unwrap().to_string();
            let answer = bank.send(amount, &time);
            prop_assert_eq!(answer.is_ok(), fits);
            if fits {
                accepted.push((now, amount));
            }
        }
    }

    // Verifies: PRL-030.
    #[test]
    fn the_answer_does_not_depend_on_the_order_of_the_rules(
        maximums in proptest::collection::vec(1..1_000_i64, 2..6), amount in 1..1_000_i64, turn in 0..6_usize,
    ) {
        let limits: Vec<Limit> = maximums.iter().enumerate().map(|(place, maximum)| {
            let period = [Period::Movement, Period::Day, Period::Month][place % 3];
            limit(&format!("l{place}"), period, *maximum)
        }).collect();
        let mut turned = limits.clone();
        turned.rotate_left(turn % limits.len());
        prop_assert_eq!(Bank::new(limits).send(amount, NOON), Bank::new(turned).send(amount, NOON));
    }
}

// Verifies: PRL-054.
#[test]
fn hours_with_another_end_are_no_choice() {
    let mut limit = night();
    let hours = limit.hours.as_mut().unwrap();
    hours.choices.push(DayWindow::new(22 * 60, 7 * 60).unwrap());
    let found = finding(check(Vec::new(), country(vec![limit])).map(|_| ()));
    assert_eq!(found, Finding::Value(code("night")));
}
