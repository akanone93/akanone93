// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Free text of a person, which never keeps the number of a payment card.
//!
//! A card number is a row of 13 to 19 digits with a valid check digit, with or without spaces and
//! hyphens. Digits written in groups are read group by group, so that two phone numbers beside each
//! other are not taken for a card; a group of more than 19 digits is searched at every place.

use std::error::Error;
use std::fmt;

use crate::Personal;

const SHORTEST: usize = 13;
const LONGEST: usize = 19;
const KEPT: usize = 4;

/// The refusal of a text that holds a card number. It says nothing about the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CardNumberFound;

impl fmt::Display for CardNumberFound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the text holds a card number")
    }
}

impl Error for CardNumberFound {}

impl Personal<String> {
    /// Protects a free text and refuses it if it holds a card number.
    ///
    /// # Errors
    ///
    /// [`CardNumberFound`] if the text holds a card number.
    pub fn refusing_card_numbers(text: String) -> Result<Self, CardNumberFound> {
        let characters: Vec<char> = text.chars().collect();
        if card_digits(&characters).is_empty() {
            Ok(Self::new(text))
        } else {
            Err(CardNumberFound)
        }
    }

    /// Protects a free text in which every card number keeps at most its last four digits. The
    /// other digits become `*`.
    #[must_use]
    pub fn masking_card_numbers(text: &str) -> Self {
        let mut characters: Vec<char> = text.chars().collect();
        // Kept digits can form a new row with the digits behind them, so the search is repeated.
        // Each round takes at least nine digits away.
        loop {
            let places = card_digits(&characters);
            if places.is_empty() {
                return Self::new(characters.into_iter().collect());
            }
            for place in places {
                if let Some(character) = characters.get_mut(place) {
                    *character = '*';
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Digit {
    place: usize,
    value: u32,
}

/// The places of all digits of card numbers except the last four of each number.
fn card_digits(characters: &[char]) -> Vec<usize> {
    let mut found = Vec::new();
    for row in rows(characters) {
        for first in 0..row.len() {
            let mut digits: Vec<Digit> = Vec::with_capacity(LONGEST);
            for group in row.iter().skip(first) {
                digits.extend(group);
                if digits.len() > LONGEST {
                    break;
                }
                if digits.len() >= SHORTEST && has_valid_check_digit(&digits) {
                    let hidden = digits.len().saturating_sub(KEPT);
                    found.extend(digits.iter().take(hidden).map(|digit| digit.place));
                }
            }
        }
    }
    found
}

/// Rows of digits that only spaces and hyphens interrupt, each as its groups.
fn rows(characters: &[char]) -> Vec<Vec<Vec<Digit>>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut group = Vec::new();
    for (place, character) in characters.iter().enumerate() {
        if let Some(value) = digit_value(*character) {
            group.push(Digit { place, value });
            continue;
        }
        close_group(&mut row, &mut group);
        if !is_separator(*character) {
            rows.push(std::mem::take(&mut row));
        }
    }
    close_group(&mut row, &mut group);
    rows.push(row);
    rows
}

/// Adds the group to the row. The digits of a long group each become a group of their own, so that
/// a card number is found at every place in it.
fn close_group(row: &mut Vec<Vec<Digit>>, group: &mut Vec<Digit>) {
    let digits = std::mem::take(group);
    if digits.len() > LONGEST {
        row.extend(digits.into_iter().map(|digit| vec![digit]));
    } else if !digits.is_empty() {
        row.push(digits);
    }
}

/// The value of a digit in the usual, the two Arabic and the full-width forms.
fn digit_value(character: char) -> Option<u32> {
    ['0', '\u{0660}', '\u{06f0}', '\u{ff10}']
        .into_iter()
        .find_map(|zero| {
            u32::from(character)
                .checked_sub(u32::from(zero))
                .filter(|value| *value < 10)
        })
}

/// Spaces and hyphens in all their forms, also those that cannot be seen.
fn is_separator(character: char) -> bool {
    character.is_whitespace()
        || matches!(
            character,
            '-' | '\u{00ad}'
                | '\u{200b}'..='\u{200f}'
                | '\u{2010}'..='\u{2015}'
                | '\u{2060}'
                | '\u{2212}'
                | '\u{fe58}'
                | '\u{fe63}'
                | '\u{feff}'
                | '\u{ff0d}'
        )
}

/// The check of ISO/IEC 7812-1: from the right, every second digit counts double.
fn has_valid_check_digit(digits: &[Digit]) -> bool {
    let sum = digits
        .iter()
        .rev()
        .enumerate()
        .fold(0_u32, |sum, (place, digit)| {
            let doubled = digit.value.saturating_mul(2);
            let counted = match (place % 2 == 1, doubled > 9) {
                (true, true) => doubled.saturating_sub(9),
                (true, false) => doubled,
                (false, _) => digit.value,
            };
            sum.saturating_add(counted)
        });
    sum % 10 == 0
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use proptest::prelude::*;
    use proptest::test_runner::{Config, RngSeed};

    use super::*;

    struct Reading;

    impl crate::Purpose for Reading {
        fn name(&self) -> &'static str {
            "test"
        }
    }

    fn is_refused(text: &str) -> bool {
        Personal::refusing_card_numbers(text.to_owned()).is_err()
    }

    fn masked(text: &str) -> String {
        Personal::masking_card_numbers(text)
            .reveal_for(&Reading)
            .clone()
    }

    /// Adds the digit that makes the check valid.
    fn with_check_digit(start: &str) -> String {
        (0..10)
            .map(|digit| format!("{start}{digit}"))
            .find(|number| {
                let digits: Vec<Digit> = number
                    .chars()
                    .map(|character| Digit {
                        place: 0,
                        value: character.to_digit(10).unwrap(),
                    })
                    .collect();
                has_valid_check_digit(&digits)
            })
            .unwrap()
    }

    // Verifies: SCR-003.
    // Example: SCR-003/a.
    #[test]
    fn a_card_number_with_spaces_is_refused_or_masked() {
        let note = "for the shoes 4111 1111 1111 1111 thanks";
        assert_eq!(
            Personal::refusing_card_numbers(note.to_owned()).err(),
            Some(CardNumberFound)
        );
        assert_eq!(masked(note), "for the shoes **** **** **** 1111 thanks");
    }

    // Verifies: SCR-003.
    #[test]
    fn every_way_of_writing_is_found() {
        let texts = [
            "4111111111111111",
            "4111-1111-1111-1111",
            "x4111111111111111x",
            "4111  1111 - 1111\u{a0}1111",
            "4111\n1111\t1111\u{2013}1111",
            "4111\u{200b}1111\u{ad}1111\u{2011}1111",
            "\u{0664}\u{0661}\u{0661}\u{0661}1111 1111 1111",
            "\u{ff14}\u{ff11}\u{ff11}\u{ff11}1111 1111 1111",
            "0911 4111 1111 1111 1111",
            "4111 1111 1111 1111 123",
            "4111 1111 1111 1111 12/27",
            "41111111111111111227123",
            "3782 822463 10005",
        ];
        for text in texts {
            assert!(is_refused(text), "{text:?}");
            assert!(!is_refused(&masked(text)), "{text:?}");
        }
    }

    // Verifies: SCR-003.
    #[test]
    fn other_numbers_are_kept() {
        let texts = [
            "",
            "4111 1111 1111 1112",
            "0911000001 0922000002",
            "on 2026-12-23 at 10:15",
            "4111 1111 1111, 1111",
            "411111111116",
        ];
        for text in texts {
            assert!(!is_refused(text), "{text:?}");
            assert_eq!(masked(text), text);
        }
    }

    // Verifies: SCR-003.
    #[test]
    fn the_refusal_says_nothing_about_the_text() {
        assert_eq!(CardNumberFound.to_string(), "the text holds a card number");
    }

    proptest! {
        #![proptest_config(Config {
            rng_seed: RngSeed::Fixed(6),
            failure_persistence: None,
            ..Config::default()
        })]

        // Verifies: SCR-003.
        #[test]
        fn at_most_the_last_four_digits_of_a_card_stay(
            start in "[1-9][0-9]{11,17}",
            gaps in prop::collection::vec("[ -]{0,2}", 19),
            before in "[a-z,.]{1,5}",
            after in "[a-z,.]{1,5}",
        ) {
            let number = with_check_digit(&start);
            let mut written = String::new();
            for (digit, gap) in number.chars().zip(gaps) {
                written.push(digit);
                written.push_str(&gap);
            }
            let text = format!("{before}{written}{after}");
            prop_assert!(is_refused(&text));
            let result = masked(&text);
            let kept: String = result.chars().filter(char::is_ascii_digit).collect();
            prop_assert!(kept.len() <= KEPT && number.ends_with(&kept));
            prop_assert!(result.starts_with(&before) && result.ends_with(&after));
        }

        // Verifies: SCR-003.
        #[test]
        fn a_masked_text_holds_no_card_number(text in "[0-9 a-]{0,120}") {
            let result = masked(&text);
            prop_assert!(!is_refused(&result));
            prop_assert_eq!(result.chars().count(), text.chars().count());
            prop_assert!(is_refused(&text) || result == text);
        }

        // Verifies: SCR-003.
        #[test]
        fn no_text_makes_the_search_panic(text in any::<String>()) {
            prop_assert!(!is_refused(&masked(&text)));
        }
    }
}
