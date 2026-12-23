// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Base64url without padding (RFC 4648 §5), with exactly one text for each sequence of bytes.

use alloc::string::String;
use alloc::vec::Vec;

const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

pub(crate) fn encode(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().saturating_mul(2));
    for chunk in bytes.chunks(3) {
        let (a, b, c) = match *chunk {
            [a, b, c] => (a, b, c),
            [a, b] => (a, b, 0),
            [a] => (a, 0, 0),
            _ => (0, 0, 0),
        };
        let sixes = [
            a >> 2,
            (a & 3) << 4 | b >> 4,
            (b & 15) << 2 | c >> 6,
            c & 63,
        ];
        let used = sixes.iter().take(chunk.len().saturating_add(1));
        text.extend(
            used.filter_map(|six| LETTERS.get(usize::from(*six)))
                .copied()
                .map(char::from),
        );
    }
    text
}

/// Refuses padding, foreign characters and unused bits that are not zero. Without the last rule
/// two texts would give the same bytes.
pub(crate) fn decode(text: &str) -> Option<Vec<u8>> {
    let sixes = text.bytes().map(six).collect::<Option<Vec<u8>>>()?;
    let mut bytes = Vec::with_capacity(text.len());
    for chunk in sixes.chunks(4) {
        match *chunk {
            [a, b] => bytes.push(a << 2 | b >> 4),
            [a, b, c] => bytes.extend([a << 2 | b >> 4, b << 4 | c >> 2]),
            [a, b, c, d] => bytes.extend([a << 2 | b >> 4, b << 4 | c >> 2, c << 6 | d]),
            _ => return None,
        }
    }
    (encode(&bytes) == text).then_some(bytes)
}

fn six(letter: u8) -> Option<u8> {
    match letter {
        b'A'..=b'Z' => letter.checked_sub(b'A'),
        b'a'..=b'z' => letter.checked_sub(b'a')?.checked_add(26),
        b'0'..=b'9' => letter.checked_sub(b'0')?.checked_add(52),
        b'-' => Some(62),
        b'_' => Some(63),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{decode, encode};
    use alloc::vec::Vec;
    use proptest::prelude::*;
    use proptest::test_runner::RngSeed;

    proptest! {
        #![proptest_config(ProptestConfig {
            rng_seed: RngSeed::Fixed(1), failure_persistence: None, ..ProptestConfig::default()
        })]

        // Verifies: PRF-003.
        #[test]
        fn bytes_come_back(bytes in any::<Vec<u8>>()) {
            prop_assert_eq!(decode(&encode(&bytes)), Some(bytes));
        }

        // Verifies: PRF-003.
        #[test]
        fn an_accepted_text_is_the_only_one_for_its_bytes(text in "[A-Za-z0-9_=+/-]{0,12}") {
            if let Some(bytes) = decode(&text) {
                prop_assert_eq!(encode(&bytes), text);
            }
        }
    }

    // Verifies: PRF-003.
    #[test]
    fn known_texts_fit_and_loose_ones_are_refused() {
        assert_eq!(encode(&[0xfb, 0xff]), "-_8");
        assert_eq!(decode("-_8"), Some([0xfb, 0xff].to_vec()));
        for text in ["-_9", "-_8=", "+/8", "A", "AAAAA", "AA A", "AA\n"] {
            assert_eq!(decode(text), None, "{text:?}");
        }
    }
}
