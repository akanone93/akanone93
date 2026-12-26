// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Schedule, interest and yearly cost, checked against a second, simple calculation.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]
#![allow(
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "the random numbers are small"
)]

mod fixed;

use fixed::{ONE, power, root, times};
use jiff::ToSpan;
use jiff::civil::{Date, Weekday, date};
use kit_ids::{BusinessZone, ClosingTime, Instant, Random, SeededRandom};
use kit_money::Ppm;
use lending::cost::{CostMethod, Flow, NoRate, of_schedule, yearly_cost};
use lending::schedule::{
    DayCount, MAX_INSTALMENTS, Method, Plan, Rhythm, Schedule, ScheduleError, daily_interest,
    schedule, to_post,
};

fn weekdays(day: Date) -> bool {
    !matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday)
}

fn ppm(parts: i32) -> Ppm {
    Ppm::new(parts).unwrap()
}

/// The loan of the worked example of §4.1, in hundredths.
fn worked() -> Plan {
    Plan {
        principal: 1_200_000,
        instalments: 6,
        rhythm: Rhythm::Monthly,
        payout: date(2027, 1, 15),
        first_due: date(2027, 2, 15),
        method: Method::Declining(ppm(240_000)),
        day_count: DayCount::Actual365,
        payout_fee: 24_000,
        instalment_fee: 0,
    }
}

fn adds_up(plan: &Plan, made: &Schedule) {
    let sum = |of: fn(&lending::schedule::Row) -> i64| made.rows.iter().map(of).sum::<i64>();
    assert_eq!(sum(|r| r.principal), plan.principal, "{plan:?}");
    assert_eq!(
        sum(lending::schedule::Row::total),
        made.total_repaid,
        "{plan:?}"
    );
    assert_eq!(sum(|r| r.interest), made.interest, "{plan:?}");
    assert_eq!(made.total_cost, made.total_repaid - made.paid_out);
    assert_eq!(made.paid_out, plan.principal - plan.payout_fee);
    assert_eq!(made.rows.last().unwrap().outstanding, 0);
    assert!(
        made.rows
            .iter()
            .all(|r| r.principal >= 0 && r.interest >= 0 && r.outstanding >= 0)
    );
}

// Verifies: LND-050.
// Example: LND-050/a.
#[test]
fn the_worked_example_is_exact() {
    let made = schedule(&worked(), weekdays).unwrap();
    let rows: Vec<_> = made
        .rows
        .iter()
        .map(|r| (r.interest, r.principal, r.total(), r.outstanding))
        .collect();
    assert_eq!(
        rows,
        [
            (24_460, 189_771, 214_231, 1_010_229),
            (18_599, 195_632, 214_231, 814_597),
            (16_604, 197_627, 214_231, 616_970),
            (12_170, 202_061, 214_231, 414_909),
            (8_457, 205_774, 214_231, 209_135),
            (4_125, 209_135, 213_260, 0),
        ]
    );
    assert_eq!((made.paid_out, made.total_repaid), (1_176_000, 1_284_415));
    assert_eq!((made.interest, made.total_cost), (84_415, 108_415));
    assert_eq!(made.rows[3].due, date(2027, 5, 15));
    assert_eq!(made.rows[3].pay, date(2027, 5, 17));
}

// Verifies: LND-009.
#[test]
fn the_worked_example_has_the_yearly_cost_of_the_document() {
    let plan = worked();
    let made = schedule(&plan, weekdays).unwrap();
    let effective = of_schedule(&made, plan.payout, plan.rhythm, CostMethod::Effective);
    let effective = effective.unwrap().parts();
    assert!((362_050..362_150).contains(&effective), "{effective}");
    // The periodic rate times 12 gives the same loan a smaller figure.
    let nominal = of_schedule(&made, plan.payout, plan.rhythm, CostMethod::Nominal);
    let month = root(ONE + i128::from(effective) * (ONE / 1_000_000), 12);
    let wanted = (month - ONE) * 12 / (ONE / 1_000_000);
    assert!((i128::from(nominal.unwrap().parts()) - wanted).abs() < 3);
}

/// The second calculation: days counted one by one, in fixed point of its own.
fn simple(plan: &Plan, rate: i128, periods: i128) -> Vec<(i128, i128)> {
    let parts = ONE / 1_000_000;
    let i = rate * parts / periods;
    let discount = power(times(ONE, ONE * ONE / (ONE + i)), plan.instalments.into());
    let principal = i128::from(plan.principal);
    // Rounded half up.
    let near = |of: i128, by: i128| (of * 2 + by) / (by * 2);
    let equal = near(principal * i, ONE - discount);
    let mut owed = principal;
    let mut from = plan.payout;
    let mut rows = Vec::new();
    for number in 1..=plan.instalments {
        let after = i64::from(number - 1);
        let due = match plan.rhythm {
            Rhythm::Weekly => plan.first_due + (7 * after).days(),
            Rhythm::Biweekly => plan.first_due + (14 * after).days(),
            _ => plan.first_due + after.months(),
        };
        let mut days = 0;
        while from < due {
            from = from.tomorrow().unwrap();
            days += 1;
        }
        let interest = near(owed * rate * days, 365 * 1_000_000);
        let principal = if number == plan.instalments {
            owed
        } else {
            (equal - interest).clamp(0, owed)
        };
        owed -= principal;
        rows.push((interest, principal));
    }
    rows
}

fn below(random: &SeededRandom, limit: u64) -> u64 {
    let mut bytes = [0; 8];
    random.fill(&mut bytes);
    u64::from_le_bytes(bytes) % limit
}

// Verifies: LND-050, LND-052.
#[test]
fn many_plans_add_up_and_agree_with_the_simple_calculation() {
    let random = SeededRandom::new(7);
    for _ in 0..600 {
        let rhythm =
            [Rhythm::Weekly, Rhythm::Biweekly, Rhythm::Monthly][below(&random, 3) as usize];
        let rate = 1 + below(&random, 1_000_000) as i32;
        let payout = date(2027, 1, 1) + (below(&random, 900) as i64).days();
        let plan = Plan {
            principal: 1 + below(&random, 500_000_000) as i64,
            instalments: 2 + below(&random, 60) as u16,
            rhythm,
            payout,
            first_due: payout + (1 + below(&random, 89) as i64).days(),
            method: Method::Declining(ppm(rate)),
            day_count: DayCount::Actual365,
            payout_fee: 0,
            instalment_fee: below(&random, 50) as i64,
        };
        let made = schedule(&plan, weekdays).unwrap();
        adds_up(&plan, &made);
        let other = simple(&plan, rate.into(), rhythm.periods().unwrap().into());
        // The exact rounding half to even may differ from the simple one by one unit at a
        // half, and a difference of one unit in a row carries on to the next rows.
        let slack = i128::from(plan.instalments) * 3;
        for (row, (interest, principal)) in made.rows.iter().zip(other) {
            assert!(
                (i128::from(row.interest) - interest).abs() <= slack,
                "{plan:?}"
            );
            assert!(
                (i128::from(row.principal) - principal).abs() <= slack * slack,
                "{plan:?}"
            );
        }
    }
}

// Verifies: LND-050, LND-051.
#[test]
fn the_edges_add_up() {
    for principal in [1, 2, 9, 10, 1_000, i64::MAX / 4] {
        for rate in [0, 1, 240_000, 1_000_000] {
            for count in [1, 2, 6, 12, MAX_INSTALMENTS] {
                for method in [
                    Method::Declining(ppm(rate)),
                    Method::Flat(ppm(rate)),
                    Method::Charge(rate.into()),
                ] {
                    let plan = Plan {
                        principal,
                        instalments: count,
                        method,
                        payout_fee: 0,
                        ..worked()
                    };
                    match schedule(&plan, weekdays) {
                        Ok(made) => adds_up(&plan, &made),
                        // Only the largest numbers have a sum that does not fit.
                        Err(error) => {
                            assert_eq!(error, ScheduleError::Overflow, "{plan:?}");
                            assert_eq!(principal, i64::MAX / 4, "{plan:?}");
                        }
                    }
                }
            }
        }
    }
    let whole = Plan {
        principal: i64::MAX,
        instalments: 1,
        method: Method::Charge(0),
        payout_fee: 0,
        ..worked()
    };
    assert_eq!(schedule(&whole, weekdays).unwrap().total_repaid, i64::MAX);
    let highest = Plan {
        principal: i64::MAX,
        method: Method::Declining(ppm(i32::MAX)),
        ..worked()
    };
    assert_eq!(schedule(&highest, weekdays), Err(ScheduleError::Overflow));
}

// Verifies: LND-050.
#[test]
fn what_has_no_schedule_is_refused() {
    let of = |plan: Plan| schedule(&plan, weekdays).unwrap_err();
    assert_eq!(
        of(Plan {
            principal: 0,
            ..worked()
        }),
        ScheduleError::Amount
    );
    assert_eq!(
        of(Plan {
            principal: -1,
            ..worked()
        }),
        ScheduleError::Amount
    );
    assert_eq!(
        of(Plan {
            payout_fee: 1_200_000,
            ..worked()
        }),
        ScheduleError::Amount
    );
    assert_eq!(
        of(Plan {
            instalment_fee: -1,
            ..worked()
        }),
        ScheduleError::Amount
    );
    assert_eq!(
        of(Plan {
            instalments: 0,
            ..worked()
        }),
        ScheduleError::Term
    );
    assert_eq!(
        of(Plan {
            instalments: MAX_INSTALMENTS + 1,
            ..worked()
        }),
        ScheduleError::Term
    );
    assert_eq!(
        of(Plan {
            rhythm: Rhythm::Single,
            ..worked()
        }),
        ScheduleError::Term
    );
    assert_eq!(
        of(Plan {
            first_due: date(2027, 1, 15),
            ..worked()
        }),
        ScheduleError::Dates
    );
    assert_eq!(
        schedule(&worked(), |_| false).unwrap_err(),
        ScheduleError::Dates
    );
}

// Verifies: LND-050.
#[test]
fn month_ends_and_a_leap_day() {
    let plan = Plan {
        payout: date(2027, 12, 31),
        first_due: date(2028, 1, 31),
        ..worked()
    };
    let made = schedule(&plan, |_| true).unwrap();
    let dues: Vec<_> = made.rows.iter().map(|r| r.due).collect();
    let wanted = [(1, 31), (2, 29), (3, 31), (4, 30), (5, 31), (6, 30)];
    assert_eq!(dues, wanted.map(|(month, day)| date(2028, month, day)));
    adds_up(&plan, &made);
    // Every month counts 30 days.
    let even = Plan {
        day_count: DayCount::Thirty360,
        ..plan
    };
    let first = schedule(&even, |_| true).unwrap().rows;
    assert_eq!(first[0].interest, 24_000);
    let second = daily_interest(first[0].outstanding, ppm(240_000), DayCount::Thirty360);
    assert_eq!(first[1].interest, to_post(second.unwrap() * 30, 0).unwrap());
    let actual = DayCount::Actual365.days(date(2028, 2, 28), date(2028, 3, 1));
    assert_eq!(actual, Ok(2));
}

// Verifies: LND-050.
#[test]
fn a_change_of_the_local_time_changes_no_number_of_days() {
    let zone = BusinessZone::parse("Europe/Paris").unwrap();
    let closing = ClosingTime::parse("00:00").unwrap();
    // The clocks go forward on 2027-03-28: that day has 23 hours and is still one day.
    let days: Vec<_> = ["2027-03-27T12:00:00.000Z", "2027-03-29T12:00:00.000Z"]
        .iter()
        .map(|at| {
            zone.business_date(Instant::parse(at).unwrap(), closing)
                .unwrap()
        })
        .map(|day| day.to_string().parse::<Date>().unwrap())
        .collect();
    assert_eq!(DayCount::Actual365.days(days[0], days[1]), Ok(2));
}

// Verifies: LND-051.
#[test]
fn what_is_posted_is_the_rounded_accrued_total() {
    let daily = daily_interest(1_200_000, ppm(240_000), DayCount::Actual365).unwrap();
    assert_eq!(daily, 789_041_095_890_411);
    let (mut accrued, mut posted) = (0_u128, 0_i64);
    for day in 1..=400 {
        accrued += daily;
        if day % 7 == 0 || day == 400 {
            posted += to_post(accrued, posted).unwrap();
            assert_eq!(posted, to_post(accrued, 0).unwrap());
        }
    }
    assert_eq!(to_post(accrued, posted + 1), Err(ScheduleError::Overflow));
    assert_eq!(
        daily_interest(-1, ppm(1), DayCount::Actual365),
        Err(ScheduleError::Amount)
    );
}

// Verifies: LND-009.
#[test]
fn a_cost_without_a_rate_is_refused_and_no_cost_is_zero() {
    let rate = |paid, days, amount, method| {
        yearly_cost(paid, &[Flow { days, amount }], Rhythm::Single, method)
    };
    let effective = CostMethod::Effective;
    assert_eq!(rate(500, 30, 500, effective), Ok(Ppm::ZERO));
    assert_eq!(rate(500, 30, 400, effective), Ok(Ppm::ZERO));
    // A cover of 500.00 with a fee of 25.00 for 30 days: 81.05%.
    let cover = rate(50_000, 30, 52_500, effective).unwrap().parts();
    assert!((810_450..810_550).contains(&cover), "{cover}");
    assert_eq!(
        rate(50_000, 30, 52_500, CostMethod::Nominal),
        Ok(ppm(608_333))
    );
    // It does not converge to a number that can be written.
    assert_eq!(rate(1, 1, i64::MAX / 2, effective), Err(NoRate));
    assert_eq!(rate(100, 1, 200, effective), Err(NoRate));
    assert_eq!(rate(1, 30, 1_000_000_000, CostMethod::Nominal), Err(NoRate));
    assert_eq!(rate(0, 30, 1, effective), Err(NoRate));
    assert_eq!(rate(1, 0, 1, effective), Err(NoRate));
}

// Verifies: LND-009.
#[test]
fn the_yearly_cost_solves_the_equation_of_the_document() {
    let random = SeededRandom::new(11);
    for _ in 0..100 {
        let payout = date(2027, 1, 15);
        let plan = Plan {
            principal: 10_000 + below(&random, 100_000_000) as i64,
            instalments: 1 + below(&random, 36) as u16,
            method: Method::Declining(ppm(below(&random, 600_000) as i32)),
            payout,
            first_due: payout + (15 + below(&random, 30) as i64).days(),
            payout_fee: below(&random, 300) as i64,
            ..worked()
        };
        let made = schedule(&plan, weekdays).unwrap();
        let x = of_schedule(&made, payout, plan.rhythm, CostMethod::Effective).unwrap();
        let parts = ONE / 1_000_000;
        let x = i128::from(x.parts()) * parts;
        let value = |x: i128| {
            // The factor of one day, so that whole days are whole powers.
            let day = root(times(ONE, ONE * ONE / (ONE + x)), 365);
            let of = |r: &lending::schedule::Row| {
                let days = DayCount::Actual365.days(payout, r.due).unwrap();
                i128::from(r.total()) * power(day, days.try_into().unwrap())
            };
            made.rows.iter().map(of).sum::<i128>()
        };
        let paid = i128::from(made.paid_out) * ONE;
        // Within 0.0001 percentage point.
        assert!(
            value(x + 2 * parts) <= paid && value((x - 2 * parts).max(0)) >= paid - ONE,
            "{plan:?}"
        );
    }
}

// Verifies: LND-050, LND-051.
#[test]
fn flat_interest_and_a_mark_up_are_spread_equally() {
    // 1,000.00 at 12% flat for 5 months: 50.00 of interest, 10.00 each.
    let flat = Plan {
        principal: 100_000,
        instalments: 5,
        method: Method::Flat(ppm(120_000)),
        payout_fee: 0,
        ..worked()
    };
    let rows = schedule(&flat, weekdays).unwrap().rows;
    assert!(
        rows.iter()
            .all(|r| (r.interest, r.principal) == (1_000, 20_000))
    );
    // A mark-up of 100 in 3: the last takes the difference, and lateness cannot change it.
    let marked = Plan {
        principal: 100,
        instalments: 3,
        method: Method::Charge(100),
        ..flat
    };
    let rows = schedule(&marked, weekdays).unwrap().rows;
    let shares: Vec<_> = rows.iter().map(|r| (r.interest, r.principal)).collect();
    assert_eq!(shares, [(33, 33), (33, 33), (34, 34)]);
    // Rounding half to even would take more than the total: it is rounded down then.
    let small = Plan {
        principal: 1_000,
        instalments: 10,
        method: Method::Charge(15),
        ..flat
    };
    let rows = schedule(&small, weekdays).unwrap().rows;
    assert_eq!(
        rows.iter().map(|r| r.interest).collect::<Vec<_>>()[8..],
        [1, 6]
    );
}
