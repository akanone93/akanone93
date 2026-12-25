// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which names and texts are accepted.
//!
//! The contract asks for the Unicode form NFC, so that a name has one stored form and one hash.
//! The same letter with its marks can be written in several ways; only one of them is accepted.

use core::ops::RangeInclusive;

use icu_normalizer::ComposingNormalizerBorrowed;

use super::alphabet::{MARKS, PLAIN};

/// The most marks behind one letter. No writing of today needs more, and a tower of marks would
/// cover the lines above it on the screen.
const MOST_MARKS: usize = 6;

/// Whether a text has at most `most` characters, only those of the list, in the form NFC, with at
/// least one that can be seen. It does not begin with a mark, which would join whatever stands
/// before the text.
pub(crate) fn is_plain(text: &str, most: usize) -> bool {
    text.chars().count() <= most
        && text.chars().all(|letter| is_in(PLAIN, letter))
        && text.chars().any(|letter| !letter.is_whitespace())
        && has_few_marks(text)
        && ComposingNormalizerBorrowed::new_nfc().is_normalized(text)
}

/// Whether one of the ranges, which stand in rising order, holds the letter.
fn is_in(ranges: &[RangeInclusive<char>], letter: char) -> bool {
    let place = ranges.partition_point(|range| *range.end() < letter);
    ranges
        .get(place)
        .is_some_and(|range| range.contains(&letter))
}

fn has_few_marks(text: &str) -> bool {
    // The start counts like a full tower, so that no mark can stand there.
    let mut marks = MOST_MARKS;
    text.chars().all(|letter| {
        marks = if is_in(MARKS, letter) {
            marks.saturating_add(1)
        } else {
            0
        };
        marks <= MOST_MARKS
    })
}

#[cfg(test)]
mod tests {
    use alloc::string::ToString as _;

    use super::{MARKS, PLAIN, is_in, is_plain};

    // Verifies: PRF-019.
    #[test]
    fn the_ranges_stand_in_rising_order() {
        for ranges in [PLAIN, MARKS] {
            assert!(ranges.iter().all(|range| range.start() <= range.end()));
            let pairs = ranges.iter().zip(ranges.iter().skip(1));
            assert!(
                pairs
                    .into_iter()
                    .all(|(one, next)| one.end() < next.start())
            );
        }
        let marks = MARKS.iter().flat_map(Clone::clone);
        assert!(marks.into_iter().all(|mark| is_in(PLAIN, mark)));
    }

    // Verifies: PRF-019. The search agrees with a look at every range.
    #[test]
    fn every_character_is_found_or_not() {
        for letter in '\0'..=char::MAX {
            let slow = PLAIN.iter().any(|range| range.contains(&letter));
            assert_eq!(is_in(PLAIN, letter), slow, "{letter:?}");
            let one = letter.to_string();
            assert!(slow || !is_plain(&one, 1), "{letter:?}");
        }
    }
}
