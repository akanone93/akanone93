// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A date of birth as the calendars that people use write it. The conversions are the usual
//! arithmetic ones; the Islamic month can begin a day earlier or later, so its neighbours count
//! as well.

/// Year, month and day in one calendar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[expect(clippy::struct_field_names, reason = "the three parts of a date")]
pub(super) struct Day {
    pub(super) year: u32,
    pub(super) month: u32,
    pub(super) day: u32,
}

/// The first year for which the conversions are made; earlier dates stay Gregorian alone.
const FIRST: u32 = 1800;

/// The same day in every calendar: Gregorian, Buddhist, Ethiopic, Persian and Islamic.
pub(super) fn everywhere(born: Day) -> Vec<Day> {
    let mut days = vec![born];
    if (FIRST..=9999).contains(&born.year) {
        let number = number(born);
        days.push(Day {
            year: born.year.saturating_add(543),
            ..born
        });
        days.extend([ethiopic(number), persian(number)]);
        let around = [number.saturating_sub(1), number, number.saturating_add(1)];
        days.extend(around.map(islamic));
    }
    days
}

/// The Julian day number of a Gregorian day.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "years from 1800 to 9999 keep every step above zero and far below the limit"
)]
const fn number(Day { year, month, day }: Day) -> u32 {
    let late = (14 - month) / 12;
    let (year, month) = (year + 4800 - late, month + 12 * late - 3);
    day + (153 * month + 2) / 5 + 365 * year + year / 4 - year / 100 + year / 400 - 32_045
}

/// Twelve months of 30 days and a thirteenth of five or six.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "a day from 1800 on lies behind the start of the calendar"
)]
const fn ethiopic(number: u32) -> Day {
    let days = number - 1_723_856;
    let (cycles, rest) = (days / 1461, days % 1461);
    let of_year = rest % 365 + 365 * (rest / 1460);
    Day {
        year: 4 * cycles + rest / 365 - rest / 1460,
        month: of_year / 30 + 1,
        day: of_year % 30 + 1,
    }
}

/// Six months of 31 days, five of 30 and a last one, with the cycle of 33 years.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "a day from 1800 on lies behind the start of the calendar"
)]
const fn persian(number: u32) -> Day {
    let days = number - 1_948_320;
    let year = 1 + (33 * days + 3) / 12_053;
    let of_year = days - (365 * (year - 1) + (8 * year + 21) / 33);
    if of_year < 186 {
        Day {
            year,
            month: of_year / 31 + 1,
            day: of_year % 31 + 1,
        }
    } else {
        Day {
            year,
            month: (of_year - 186) / 30 + 7,
            day: (of_year - 186) % 30 + 1,
        }
    }
}

/// Months of 30 and 29 days in turn, with eleven leap years in thirty.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "a day from 1800 on lies behind the start of the calendar"
)]
const fn islamic(number: u32) -> Day {
    let days = number - 1_948_440;
    let year = (30 * days + 10_646) / 10_631;
    let start = 354 * (year - 1) + (3 + 11 * year) / 30;
    let of_year = days - start;
    // The months have 59 days in pairs; the last day of a leap year belongs to the twelfth.
    let month = if of_year >= 354 {
        12
    } else {
        2 * (of_year / 59) + if of_year % 59 >= 30 { 2 } else { 1 }
    };
    let before = 59 * ((month - 1) / 2) + 30 * ((month - 1) % 2);
    Day {
        year,
        month,
        day: of_year - before + 1,
    }
}

#[cfg(test)]
mod tests {
    use super::{Day, ethiopic, everywhere, islamic, number, persian};

    const fn day(year: u32, month: u32, day: u32) -> Day {
        Day { year, month, day }
    }

    // Verifies: IDN-005.
    #[test]
    fn known_days_have_their_names_in_each_calendar() {
        assert_eq!(ethiopic(number(day(2007, 9, 12))), day(2000, 1, 1));
        assert_eq!(ethiopic(number(day(2007, 9, 11))), day(1999, 13, 6));
        assert_eq!(ethiopic(number(day(1990, 5, 20))), day(1982, 9, 12));
        assert_eq!(persian(number(day(2000, 3, 20))), day(1379, 1, 1));
        assert_eq!(persian(number(day(2001, 3, 20))), day(1379, 12, 30));
        assert_eq!(persian(number(day(1990, 9, 23))), day(1369, 7, 1));
        assert_eq!(islamic(number(day(2000, 4, 6))), day(1421, 1, 1));
        assert_eq!(islamic(number(day(2000, 4, 5))), day(1420, 12, 30));
        assert_eq!(islamic(number(day(2000, 5, 6))), day(1421, 2, 1));
    }

    // Verifies: IDN-005.
    #[test]
    fn a_day_later_is_a_day_later_in_every_calendar() {
        let first = number(day(1900, 1, 1));
        for calendar in [ethiopic, persian, islamic] {
            for number in first..first + 60_000 {
                let (one, next) = (calendar(number), calendar(number + 1));
                let same_month = next
                    == Day {
                        day: one.day + 1,
                        ..one
                    };
                let new_month = next == day(one.year, one.month + 1, 1);
                let new_year = one.month >= 12 && next == day(one.year + 1, 1, 1);
                assert!(same_month || new_month || new_year, "{one:?} {next:?}");
            }
        }
    }

    // Verifies: IDN-005.
    #[test]
    fn a_date_long_ago_stays_as_it_is() {
        assert_eq!(everywhere(day(1799, 12, 31)), [day(1799, 12, 31)]);
        assert_eq!(everywhere(day(1800, 1, 1)).len(), 7);
    }
}
