// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which new PINs are refused because they are easy to guess.

use std::time::Duration;

use proofs::{Date, Instant, Phone, Word as _};

use super::calendar::{Day, everywhere};
use crate::Pin;
use crate::settings::Settings;

/// PINs that people choose most often, beside those that the other rules find: pairs, keypad
/// patterns and well-known numbers.
const OF_THE_RELEASE: &[&str] = &[
    "1004", "1010", "1122", "1212", "1313", "1342", "2000", "2001", "2020", "2580", "4321", "5683",
    "6969", "7410", "8520", "0852", "0147", "1379", "1397", "2468", "1357", "13579", "24680",
    "12321", "11223", "112233", "121212", "123123", "123321", "101010", "131313", "147258",
    "147369", "147852", "159357", "159753", "102030", "112211", "123454", "123654", "135790",
    "246810", "252525", "258000", "258456", "321321", "420420", "456123", "520520", "696969",
    "789456", "789789", "987123", "11223344", "12121212", "12312312", "12341234", "12344321",
    "14725836", "10203040", "19191919", "20002000", "20202020",
];

/// What is left of a waiting time; never less than nothing.
pub(crate) fn rest(until: Instant, now: Instant) -> Duration {
    Duration::from_millis(until.since(now).unwrap_or(0))
}

/// What `identity` tells about the person, only to refuse a PIN that shows it. It is never
/// stored.
#[derive(Clone, Default)]
pub struct Personal {
    /// The date of birth.
    pub birth_date: Option<Date>,
    /// The own phone number.
    pub phone: Option<Phone>,
}

impl Personal {
    /// The date of birth in every calendar that people use.
    fn birth_dates(&self) -> Vec<Day> {
        let read = |date: &Date| {
            let text = date.write();
            let part = |from, to| text.get(from..to)?.parse().ok();
            Some(everywhere(Day {
                year: part(0, 4)?,
                month: part(5, 7)?,
                day: part(8, 10)?,
            }))
        };
        self.birth_date.as_ref().and_then(read).unwrap_or_default()
    }
}

/// Whether a new PIN is refused: another length, one digit, a sequence, a date of birth, a part
/// of the own number, or one of the lists.
pub(crate) fn is_weak(pin: &Pin, person: &Personal, settings: &Settings) -> bool {
    let digits = pin.digits();
    digits.len() != settings.length()
        || is_sequence(digits)
        || person.birth_dates().iter().any(|date| shows(digits, *date))
        || person.phone.as_ref().is_some_and(|phone| {
            let number = phone.write();
            let mut runs = digits.windows(4);
            runs.any(|run| number.as_bytes().windows(4).any(|part| part == run))
        })
        || OF_THE_RELEASE.iter().any(|weak| weak.as_bytes() == digits)
        || settings.weak().iter().any(|weak| weak.as_bytes() == digits)
}

/// One digit again and again, or each digit one above or one below the one before, where 0
/// follows 9.
fn is_sequence(digits: &[u8]) -> bool {
    let steps = |one: u8, other: u8| other.wrapping_add(10).wrapping_sub(one) % 10;
    [0, 1, 9].into_iter().any(|step| {
        digits.windows(2).all(|pair| match pair {
            [one, other] => steps(*one, *other) == step,
            _ => true,
        })
    })
}

/// Whether the digits are day, month and year in any order, with two or four digits of the year,
/// with or without a zero in front of day and month, or two of the three, or the year alone.
fn shows(digits: &[u8], Day { year, month, day }: Day) -> bool {
    let years = [format!("{year:04}"), format!("{:02}", year % 100)];
    let months = [format!("{month:02}"), month.to_string()];
    let days = [format!("{day:02}"), day.to_string()];
    let is = |parts: &[&String]| {
        parts
            .iter()
            .flat_map(|part| part.bytes())
            .eq(digits.iter().copied())
    };
    years.iter().any(|y| {
        is(&[y])
            || months.iter().any(|m| {
                is(&[m, y])
                    || is(&[y, m])
                    || days.iter().any(|d| {
                        let orders: [&[&String]; 10] = [
                            &[d, m, y],
                            &[m, d, y],
                            &[y, m, d],
                            &[y, d, m],
                            &[d, y, m],
                            &[m, y, d],
                            &[d, m],
                            &[m, d],
                            &[d, y],
                            &[y, d],
                        ];
                        orders.into_iter().any(is)
                    })
            })
    })
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::arithmetic_side_effects,
        reason = "small fixed numbers, and an overflow stops the test"
    )]

    use super::{OF_THE_RELEASE, Personal, is_weak};
    use crate::Pin;
    use crate::settings::Settings;
    use proofs::Word as _;
    use proptest::prelude::*;

    fn settings(length: usize) -> Settings {
        let mut settings = Settings::default();
        settings
            .set("identity.pinLength", &[length.to_string()])
            .unwrap();
        settings
    }

    fn weak(pin: &str, person: &Personal) -> bool {
        let pin = Pin::read(pin.as_bytes()).unwrap();
        is_weak(&pin, person, &settings(pin.digits().len()))
    }

    fn person() -> Personal {
        Personal {
            birth_date: Some(proofs::Date::read("1990-05-20").unwrap()),
            phone: Some(proofs::Phone::read("+251911223344").unwrap()),
        }
    }

    // Verifies: IDN-005.
    #[test]
    fn one_digit_and_sequences_are_refused() {
        for pin in [
            "0000", "777777", "99999999", "1234", "123456", "4321", "876543", "789012", "210987",
        ] {
            assert!(weak(pin, &Personal::default()), "{pin}");
        }
        for pin in ["738291", "4829", "1235", "482913"] {
            assert!(!weak(pin, &person()), "{pin}");
        }
    }

    // Verifies: IDN-005.
    #[test]
    fn the_date_of_birth_is_refused_in_every_order_and_calendar() {
        for pin in [
            "200590", "052090", "900520", "902005", "199005", "2005", "0520", "1990", "20051990",
            "19900520", "20590", "0590", "9005", "2090",
            // 12-09-1982 Ethiopic, 30-02-1369 Persian, 25-10-1410 Islamic, 2533 Buddhist.
            "120982", "1982", "300269", "1369", "251010", "1410", "2533", "200533",
        ] {
            assert!(weak(pin, &person()), "{pin}");
            assert!(weak(pin, &person()));
        }
        assert!(!weak("200590", &Personal::default()));
        assert!(!weak("210690", &person()));
    }

    // Verifies: IDN-005.
    #[test]
    fn four_digits_in_a_row_of_the_own_number_are_refused() {
        for pin in ["2519", "9112", "722334", "3344", "91122334", "251907"] {
            assert!(weak(pin, &person()), "{pin}");
        }
        assert!(!weak("911722", &person()));
        assert!(!weak("722334", &Personal::default()));
    }

    // Verifies: IDN-005.
    #[test]
    fn another_length_and_the_lists_are_refused() {
        let pin = |text: &str| Pin::read(text.as_bytes()).unwrap();
        let mut settings = settings(6);
        assert!(is_weak(&pin("7382"), &Personal::default(), &settings));
        assert!(is_weak(&pin("73829104"), &Personal::default(), &settings));
        assert!(is_weak(&pin("121212"), &Personal::default(), &settings));
        assert!(!is_weak(&pin("738291"), &Personal::default(), &settings));
        settings
            .set("identity.pinWeakList", &["738291".to_owned()])
            .unwrap();
        assert!(is_weak(&pin("738291"), &Personal::default(), &settings));
        assert!(is_weak(&pin("121212"), &Personal::default(), &settings));
        assert!(
            OF_THE_RELEASE
                .iter()
                .all(|weak| Pin::read(weak.as_bytes()).is_some())
        );
    }

    proptest! {
        // Verifies: IDN-005.
        #[test]
        fn a_run_of_the_own_number_is_always_refused(
            number in "[1-9][0-9]{8,13}", place in 0_usize..6, one in 0_u8..10, other in 0_u8..10,
        ) {
            let person = Personal {
                birth_date: None,
                phone: Some(proofs::Phone::read(&format!("+{number}")).unwrap()),
            };
            let run = &number[place..place + 4];
            for pin in [format!("{run}{one}{other}"), format!("{one}{run}{other}")] {
                prop_assert!(weak(&pin, &person));
            }
        }

        // Verifies: IDN-005.
        #[test]
        fn every_sequence_with_one_step_is_refused(
            start in 0_u8..10, step in prop::sample::select(vec![0_u8, 1, 9]), length in 4_u8..=8,
        ) {
            let pin: String = (0..length)
                .map(|place| char::from(b'0' + (start + place * step) % 10))
                .collect();
            prop_assert!(weak(&pin, &Personal::default()));
        }
    }
}
