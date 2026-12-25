// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Free text of a person, which never keeps the number of a payment card.
//!
//! A card number is a row of 13 to 19 digits with a valid check digit, at every place of a longer
//! row too. Between two digits of a row may stand any number of spaces and hyphens, or one other
//! character that is neither a letter nor a digit. Other long numbers can have a valid check digit
//! by chance and are then treated in the same way.

use std::error::Error;
use std::fmt;

use crate::Purpose;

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

/// A text that a person has written, in which no card number was found or left. It is made only by
/// the two functions that search it. Like every value of the class personal it refuses to become
/// text for a log, event, record or error, and leaves the wrapper only through
/// [`Self::reveal_for`].
///
/// A function that stores or passes on such a text asks for this type, so that a text which was
/// not searched does not compile:
///
/// ```
/// // Verifies: SCR-003.
/// fn store_note(note: &kit_class::FreeText) {}
/// store_note(&kit_class::FreeText::masking_card_numbers("for the shoes"));
/// ```
///
/// ```compile_fail,E0308
/// // Verifies: SCR-003.
/// fn store_note(note: &kit_class::FreeText) {}
/// store_note(&kit_class::Personal::new(String::from("for the shoes")));
/// ```
///
/// ```compile_fail,E0451
/// // Verifies: SCR-003.
/// let note = kit_class::FreeText { text: String::from("for the shoes") };
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct FreeText {
    text: String,
}

impl FreeText {
    /// Protects a free text and refuses it if it holds a card number.
    ///
    /// # Errors
    ///
    /// [`CardNumberFound`] if the text holds a card number.
    pub fn refusing_card_numbers(text: String) -> Result<Self, CardNumberFound> {
        let characters: Vec<char> = text.chars().collect();
        if card_digits(&characters).is_empty() {
            Ok(Self { text })
        } else {
            Err(CardNumberFound)
        }
    }

    /// Protects a free text in which every card number keeps at most its last four digits. The
    /// other digits become `*`.
    #[must_use]
    pub fn masking_card_numbers(text: &str) -> Self {
        let mut characters: Vec<char> = text.chars().collect();
        // Every number is found in this one search, and at least nine digits of each become `*`,
        // so the digits that stay never form a new row across them.
        for place in card_digits(&characters) {
            if let Some(character) = characters.get_mut(place) {
                *character = '*';
            }
        }
        Self {
            text: characters.into_iter().collect(),
        }
    }

    /// Gives the bare text for the named purpose. The caller answers for it from here on.
    #[must_use]
    pub fn reveal_for<P: Purpose>(&self, _purpose: &P) -> &str {
        &self.text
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
        for length in SHORTEST..=LONGEST {
            for digits in row.windows(length) {
                if has_valid_check_digit(digits) {
                    let hidden = length.saturating_sub(KEPT);
                    found.extend(digits.iter().take(hidden).map(|digit| digit.place));
                }
            }
        }
    }
    found
}

/// Rows of digits that nothing interrupts but gaps that can stand inside a number.
fn rows(characters: &[char]) -> Vec<Vec<Digit>> {
    let mut rows = Vec::new();
    let mut row: Vec<Digit> = Vec::new();
    let mut gap = Vec::new();
    for (place, character) in characters.iter().enumerate() {
        if let Some(value) = digit_value(*character) {
            if !can_stand_inside(&gap) {
                rows.push(std::mem::take(&mut row));
            }
            gap.clear();
            row.push(Digit { place, value });
        } else {
            gap.push(*character);
        }
    }
    rows.push(row);
    rows
}

/// Whether a person could write these characters between two digits of one number.
fn can_stand_inside(gap: &[char]) -> bool {
    match gap {
        [one] if !one.is_alphanumeric() => true,
        several => several.iter().all(|character| is_separator(*character)),
    }
}

/// The zeros of all scripts with decimal digits in Unicode 17. The other nine digits of a script
/// follow its zero.
const ZEROS: [u32; 77] = [
    0x0030, 0x0660, 0x06F0, 0x07C0, 0x0966, 0x09E6, 0x0A66, 0x0AE6, 0x0B66, 0x0BE6, 0x0C66, 0x0CE6,
    0x0D66, 0x0DE6, 0x0E50, 0x0ED0, 0x0F20, 0x1040, 0x1090, 0x17E0, 0x1810, 0x1946, 0x19D0, 0x1A80,
    0x1A90, 0x1B50, 0x1BB0, 0x1C40, 0x1C50, 0xA620, 0xA8D0, 0xA900, 0xA9D0, 0xA9F0, 0xAA50, 0xABF0,
    0xFF10, 0x104A0, 0x10D30, 0x10D40, 0x11066, 0x110F0, 0x11136, 0x111D0, 0x112F0, 0x11450,
    0x114D0, 0x11650, 0x116C0, 0x116D0, 0x116DA, 0x11730, 0x118E0, 0x11950, 0x11BF0, 0x11C50,
    0x11D50, 0x11DA0, 0x11DE0, 0x11F50, 0x16130, 0x16A60, 0x16AC0, 0x16B50, 0x16D70, 0x1CCF0,
    0x1D7CE, 0x1D7D8, 0x1D7E2, 0x1D7EC, 0x1D7F6, 0x1E140, 0x1E2F0, 0x1E4F0, 0x1E5F1, 0x1E950,
    0x1FBF0,
];

/// The value of a decimal digit of any script.
fn digit_value(character: char) -> Option<u32> {
    character.to_digit(10).or_else(|| {
        let below = ZEROS.partition_point(|zero| *zero <= u32::from(character));
        let zero = ZEROS.get(below.checked_sub(1)?)?;
        u32::from(character)
            .checked_sub(*zero)
            .filter(|value| *value < 10)
    })
}

/// Spaces and hyphens in all their forms, and signs that cannot be seen or only change how the
/// character before them looks. Four of them count as letters although they show nothing.
fn is_separator(character: char) -> bool {
    character.is_whitespace()
        || matches!(
            character,
            '-' | '\u{00ad}'
                | '\u{034f}'
                | '\u{061c}'
                | '\u{115f}'
                | '\u{1160}'
                | '\u{180e}'
                | '\u{200b}'..='\u{200f}'
                | '\u{2010}'..='\u{2015}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2043}'
                | '\u{2060}'..='\u{206f}'
                | '\u{20e3}'
                | '\u{2212}'
                | '\u{3164}'
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{fe58}'
                | '\u{fe63}'
                | '\u{feff}'
                | '\u{ff0d}'
                | '\u{ffa0}'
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
        FreeText::refusing_card_numbers(text.to_owned()).is_err()
    }

    fn masked(text: &str) -> String {
        FreeText::masking_card_numbers(text)
            .reveal_for(&Reading)
            .to_owned()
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
            FreeText::refusing_card_numbers(note.to_owned()).err(),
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
            "14111111111111111",
            "41111111111111112",
            "411111111111111112",
            "14111 1111 1111 1111",
            "4111111111111111 0128",
            "4111.1111.1111.1111",
            "4111/1111/1111/1111",
            "4111_1111_1111_1111",
            "4.1.1.1.1.1.1.1.1.1.1.1.1.1.1.1",
            "4111\u{61c}1111\u{34f}1111\u{2043}1111",
            "4\u{fe0f}\u{20e3}111\u{2061} 1111 1111 1111",
            "\u{96a}\u{967}\u{967}\u{967}1111 1111 1111",
            "4111\u{3164}1111\u{115f}1111\u{ffa0}1111",
            "\u{1d7d2}\u{1d7cf}\u{1d7cf}\u{1d7cf}1111 1111 1111",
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
            "8226 1615 6116 8607",
            "0911000001, 0922000002",
            "0911000001 or 0922000002",
            "4111 1111 1111 a 1111",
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
    fn a_number_inside_a_longer_row_keeps_its_last_four_digits() {
        assert_eq!(masked("14111111111111111"), "1************1111");
        assert_eq!(
            masked("no. 14111.1111.1111.1111"),
            "no. 1****.****.****.1111"
        );
    }

    // Verifies: SCR-003.
    #[test]
    fn a_valid_part_of_another_number_counts_as_a_card() {
        // Nothing tells a card number from a part of other digits that passes the check.
        for text in ["4111 1111 1111 1112", "0911000001 0922000002"] {
            assert!(is_refused(text), "{text:?}");
            assert!(!is_refused(&masked(text)), "{text:?}");
        }
    }

    // Verifies: SCR-003.
    #[test]
    fn the_zeros_are_sorted_and_their_digits_do_not_overlap() {
        assert!(ZEROS.is_sorted_by(|left, right| left + 10 <= *right));
        let of = |character| digit_value(character);
        assert_eq!((of('\u{966}'), of('\u{96f}')), (Some(0), Some(9)));
        for other in ['a', '/', ':', '\u{970}', '\u{965}', '\u{b2}', '\u{10ffff}'] {
            assert_eq!(of(other), None, "{other:?}");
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
        fn a_card_is_found_among_other_digits(
            start in "[1-9][0-9]{11,17}",
            sign in any::<char>().prop_filter("no letter or digit", |c| !c.is_alphanumeric()),
            before in "[0-9]{0,8}",
            after in "[0-9]{0,8}",
        ) {
            let number = with_check_digit(&start);
            let mut text = before;
            for digit in number.chars() {
                text.push(digit);
                text.push(sign);
            }
            text.push_str(&after);
            prop_assert!(is_refused(&text));
            prop_assert!(!is_refused(&masked(&text)));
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
