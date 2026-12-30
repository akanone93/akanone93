// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Names that are equal or look alike (MER-021).

use std::collections::BTreeSet;

use serde_json::{Value, json};

/// The longest name in characters.
pub(crate) const LONGEST: usize = 60;

/// Characters of other scripts and digits that look like a Latin letter.
const ALIKE: &[(char, char)] = &[
    ('0', 'o'),
    ('1', 'l'),
    ('i', 'l'),
    ('|', 'l'),
    ('3', 'e'),
    ('4', 'a'),
    ('5', 's'),
    ('8', 'b'),
    ('\u{0430}', 'a'),
    ('\u{0435}', 'e'),
    ('\u{043e}', 'o'),
    ('\u{0440}', 'p'),
    ('\u{0441}', 'c'),
    ('\u{0443}', 'y'),
    ('\u{0445}', 'x'),
    ('\u{0456}', 'l'),
    ('\u{0455}', 's'),
    ('\u{0458}', 'j'),
    ('\u{03b1}', 'a'),
    ('\u{03bf}', 'o'),
    ('\u{03c1}', 'p'),
    ('\u{03bd}', 'v'),
    ('\u{03b9}', 'l'),
    ('\u{00e0}', 'a'),
    ('\u{00e1}', 'a'),
    ('\u{00e2}', 'a'),
    ('\u{00e4}', 'a'),
    ('\u{00e8}', 'e'),
    ('\u{00e9}', 'e'),
    ('\u{00ea}', 'e'),
    ('\u{00eb}', 'e'),
    ('\u{00ed}', 'l'),
    ('\u{00f3}', 'o'),
    ('\u{00f6}', 'o'),
    ('\u{00fa}', 'u'),
    ('\u{00fc}', 'u'),
    ('\u{00e7}', 'c'),
    ('\u{00f1}', 'n'),
];

/// Letters and digits in small letters: what makes two names the same.
fn fold(name: &str) -> String {
    let small = name.chars().flat_map(char::to_lowercase);
    small.filter(|c| c.is_alphanumeric()).collect()
}

/// The picture of a name: characters that look alike are one.
fn picture(name: &str) -> Vec<char> {
    let one = |c: char| {
        let found = ALIKE.iter().find(|(from, _)| *from == c);
        found.map_or(c, |(_, to)| *to)
    };
    let small = name.chars().flat_map(char::to_lowercase);
    let single: String = small.map(one).filter(|c| c.is_alphanumeric()).collect();
    // Two letters side by side that are drawn as one.
    let mut drawn: Vec<char> = single
        .replace("rn", "m")
        .replace("vv", "w")
        .chars()
        .collect();
    // A letter written twice is easily read as one.
    drawn.dedup();
    drawn
}

/// The picture, and the picture without any one of its characters: two names that differ in one
/// place share a key, and an index finds them.
fn keys(name: &str) -> BTreeSet<String> {
    let drawn = picture(name);
    let mut all: BTreeSet<String> = BTreeSet::from([drawn.iter().collect()]);
    if drawn.len() > 4 {
        for left_out in 0..drawn.len() {
            let kept = drawn
                .iter()
                .enumerate()
                .filter(|(place, _)| *place != left_out);
            all.insert(kept.map(|(_, c)| c).collect());
        }
    }
    all
}

/// Whether a name can be shown to a payer: some letters, and no character that hides or turns
/// others.
pub(crate) fn proper(name: &str) -> bool {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{00ad}')
    };
    name.chars().count() <= LONGEST
        && !name.chars().any(hidden)
        && name.trim() == name
        && fold(name).chars().count() >= 2
}

/// What the database compares with every other merchant.
pub(crate) fn given(name: &str, reserved: &[String]) -> Value {
    let (folded, own) = (fold(name), keys(name));
    let same = reserved.iter().any(|other| fold(other) == folded);
    let similar = reserved.iter().any(|other| !keys(other).is_disjoint(&own));
    json!({"fold": folded, "keys": own, "reserved": same, "similar": similar})
}

#[cfg(test)]
mod tests {
    use super::{given, proper};

    #[expect(clippy::indexing_slicing, reason = "a test may stop")]
    fn flags(name: &str, reserved: &str) -> (bool, bool) {
        let found = given(name, &[reserved.to_owned()]);
        (found["reserved"] == true, found["similar"] == true)
    }

    // Verifies: MER-021 (U, S).
    #[test]
    fn a_name_that_is_drawn_alike_is_similar() {
        assert_eq!(flags("corner  SHOP!", "Corner Shop"), (true, true));
        for name in [
            "C0rner Shop",
            "Corner Shops",
            "Comer Shop",
            "\u{0421}orner Shop",
            "Cornner Shop",
        ] {
            assert_eq!(flags(name, "Corner Shop"), (false, true), "{name}");
        }
        assert_eq!(flags("River Bakery", "Corner Shop"), (false, false));
    }

    // Verifies: MER-021 (S).
    #[test]
    fn a_name_hides_nothing() {
        for name in ["Shop\u{202e}pohs", "A\u{200b}bc", " Shop", "--", "a\nb", ""] {
            assert!(!proper(name), "{name:?}");
        }
        assert!(proper("Corner Shop 24"));
    }
}
