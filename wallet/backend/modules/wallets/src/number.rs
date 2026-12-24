// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The visible number of a wallet in the form `own` (§4.4).

use kit_ids::Random;

use crate::Fault;

/// The remainder of a decimal number by 97; `None` for other signs.
fn mod_97(digits: &str) -> Option<u32> {
    digits.chars().try_fold(0_u32, |rest, sign| {
        let digit = sign.to_digit(10)?;
        rest.checked_mul(10)?.checked_add(digit)?.checked_rem(97)
    })
}

/// Whether the text is a number of a wallet: 10 to 16 digits, the first not 0, with two right
/// check digits by ISO 7064 MOD 97-10.
#[must_use]
pub fn is_wallet_number(text: &str) -> bool {
    (10..=16).contains(&text.len()) && !text.starts_with('0') && mod_97(text) == Some(1)
}

/// A digit from 0 to `below - 1`, each equally often.
fn draw(random: &dyn Random, below: u8) -> Result<u8, Fault> {
    let limit = u8::MAX
        .checked_div(below)
        .and_then(|times| times.checked_mul(below))
        .ok_or(Fault::Damaged("digits"))?;
    let mut byte = [u8::MAX];
    // A source that gives no usable byte in this many draws is broken.
    for _ in 0..256 {
        random.fill(&mut byte);
        let [value] = byte;
        if value < limit {
            return value.checked_rem(below).ok_or(Fault::Damaged("digits"));
        }
    }
    Err(Fault::Damaged("random"))
}

/// A new number with this many digits, the two check digits included.
pub(crate) fn new_number(random: &dyn Random, digits: u8) -> Result<String, Fault> {
    if !(10..=16).contains(&digits) {
        return Err(Fault::invalid("wallet.numberFormat"));
    }
    let free = digits.saturating_sub(2);
    let mut text = String::new();
    text.push(char::from(b'1'.saturating_add(draw(random, 9)?)));
    for _ in 1..free {
        text.push(char::from(b'0'.saturating_add(draw(random, 10)?)));
    }
    let rest = mod_97(&format!("{text}00")).ok_or(Fault::Damaged("digits"))?;
    let check = 98_u32.saturating_sub(rest);
    Ok(format!("{text}{check:02}"))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests may stop")]

    use kit_ids::SeededRandom;

    use super::*;

    // Verifies: WAL-005.
    #[test]
    fn every_new_number_has_right_check_digits_and_a_wrong_digit_is_seen() {
        let random = SeededRandom::new(5);
        for digits in 10..=16_u8 {
            for _ in 0..200 {
                let number = new_number(&random, digits).unwrap();
                assert_eq!(number.len(), usize::from(digits));
                assert!(is_wallet_number(&number), "{number}");
                let mut wrong = number.into_bytes();
                let last = wrong.pop().unwrap();
                wrong.push(if last == b'9' { b'0' } else { last + 1 });
                assert!(!is_wallet_number(std::str::from_utf8(&wrong).unwrap()));
            }
        }
    }
}
