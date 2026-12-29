// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What text of others may look like, the search by name and the masked forms.

/// Characters that change how text around them is shown.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

/// Whether a text of a biller may stand in a page: short, visible, and without anything that
/// could be taken for markup, a link or an address.
pub(crate) fn plain(text: &str, longest: usize) -> bool {
    let lower = text.to_lowercase();
    let dotted = lower.split_whitespace().any(|word| {
        word.split_once('.').is_some_and(|(before, after)| {
            let letters = after.chars().take_while(char::is_ascii_alphabetic).count();
            before.chars().count() > 1 && letters > 1
        })
    });
    !text.trim().is_empty()
        && text.chars().count() <= longest
        && !text.chars().any(is_hidden)
        && !dotted
        && ["://", "www.", "<", ">", "@"]
            .iter()
            .all(|bad| !lower.contains(bad))
}

/// Whether two words differ by at most one wrong, missing or swapped letter.
fn near(one: &[char], other: &[char]) -> bool {
    let same = one.iter().zip(other).take_while(|(a, b)| a == b).count();
    let (rest_one, rest_other) = (one.get(same..), other.get(same..));
    let (Some(a), Some(b)) = (rest_one, rest_other) else {
        return false;
    };
    let tail = |text: &'_ [char], from: usize| text.get(from..).unwrap_or_default().to_vec();
    a == b
        || tail(a, 1) == tail(b, 1)
        || tail(a, 1) == b
        || a == tail(b, 1)
        || (a.first() == b.get(1) && a.get(1) == b.first() && tail(a, 2) == tail(b, 2))
}

/// Whether every word of the query is in the name: as a beginning of a word, or, from five
/// letters on, with one mistake (PMT-004).
pub(crate) fn found(query: &str, name: &str) -> bool {
    let name = name.to_lowercase();
    let words: Vec<&str> = name.split_whitespace().collect();
    query.to_lowercase().split_whitespace().all(|asked| {
        let asked_chars: Vec<char> = asked.chars().collect();
        words.iter().any(|word| {
            let chars: Vec<char> = word.chars().collect();
            word.starts_with(asked) || (chars.len() >= 5 && near(&asked_chars, &chars))
        })
    })
}

#[cfg(test)]
mod tests {
    use super::{found, plain};

    // Verifies: PMT-004.
    #[test]
    fn one_mistake_in_a_long_word_is_found() {
        for query in [
            "water",
            "watre",
            "wter",
            "wqter",
            "wateer",
            "off",
            "WATER offi",
        ] {
            assert!(found(query, "Water Office"), "{query}");
        }
        for query in ["wtaer office x", "wqqer", "gas", "ofice1234", "offce gas"] {
            assert!(!found(query, "Water Office"), "{query}");
        }
    }

    #[test]
    fn text_with_a_link_or_hidden_letters_is_refused() {
        assert!(plain("St. Mary School", 80));
        for bad in [
            "Pay at http://x.example",
            "www.example",
            "pay.example.com",
            "<b>Water</b>",
            "Wa\u{202e}ter",
            "a\nb",
            "  ",
            "x@y",
        ] {
            assert!(!plain(bad, 80), "{bad}");
        }
    }
}
