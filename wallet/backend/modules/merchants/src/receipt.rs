// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The code of a receipt (MER-053): nine random characters and one that checks them, without
//! characters that are easily confused.

use kit_ids::Random;

use crate::{MerchantModule, Outside};

/// 29 characters: a prime, so that the check finds every wrong character and every two that are
/// exchanged.
const ALPHABET: &[u8; 29] = b"23456789BCDFGHJKLMNPQRSTVWXYZ";
const DRAWN: usize = 9;

fn check(places: &[usize]) -> usize {
    let weighted = places
        .iter()
        .zip(2_usize..)
        .map(|(place, weight)| place.saturating_mul(weight));
    weighted
        .fold(0_usize, usize::saturating_add)
        .checked_rem(ALPHABET.len())
        .unwrap_or(0)
}

fn letter(place: usize) -> char {
    ALPHABET.get(place).copied().map_or('2', char::from)
}

/// A character with the same chance for each of the alphabet.
fn draw(random: &dyn Random) -> usize {
    loop {
        let mut byte = [0_u8];
        random.fill(&mut byte);
        let [byte] = byte;
        // 232 is the last multiple of 29 below 256.
        if byte < 232 {
            return usize::from(byte).checked_rem(ALPHABET.len()).unwrap_or(0);
        }
    }
}

/// Whether the text can be a receipt code at all.
pub(crate) fn proper(text: &str) -> bool {
    let place = |b: u8| ALPHABET.iter().position(|known| *known == b);
    let places: Option<Vec<usize>> = text.bytes().map(place).collect();
    places.is_some_and(|places| match places.split_last() {
        Some((last, drawn)) => drawn.len() == DRAWN && check(drawn) == *last,
        None => false,
    })
}

impl<O: Outside> MerchantModule<O> {
    pub(crate) fn receipt(&self) -> String {
        let places: Vec<usize> = (0..DRAWN).map(|_| draw(&*self.random)).collect();
        let last = letter(check(&places));
        places.into_iter().map(letter).chain([last]).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{ALPHABET, check, letter, proper};

    // Verifies: MER-053 (U).
    #[expect(clippy::indexing_slicing, reason = "a test may stop")]
    #[test]
    fn a_receipt_code_with_a_wrong_or_exchanged_character_is_none() {
        let places = [3, 28, 0, 7, 7, 12, 19, 1, 25];
        let code: String = places
            .iter()
            .chain([&check(&places)])
            .map(|p| letter(*p))
            .collect();
        assert!(proper(&code));
        let good: Vec<char> = code.chars().collect();
        for at in 0..good.len() {
            for other in ALPHABET
                .iter()
                .map(|b| char::from(*b))
                .filter(|c| *c != good[at])
            {
                let mut bad = good.clone();
                bad[at] = other;
                assert!(!proper(&bad.iter().collect::<String>()), "{bad:?}");
            }
            if at > 0 && good[at] != good[at - 1] {
                let mut bad = good.clone();
                bad.swap(at, at - 1);
                assert!(!proper(&bad.iter().collect::<String>()), "{bad:?}");
            }
        }
        for text in ["", "ABC", "2222222222Z", "a222222222"] {
            assert!(!proper(text));
        }
    }
}
