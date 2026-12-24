// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! PINs, codes, card, account and phone numbers in texts. A customer's secret is removed
//! before the text is stored; a text of staff that holds or asks for one is refused.

/// Words after which a number is a secret.
const SECRET: [&str; 7] = ["pin", "password", "passcode", "otp", "cvv", "cvc", "code"];
/// Words with which somebody is asked for something.
const ASKING: [&str; 11] = [
    "send", "tell", "give", "share", "enter", "type", "confirm", "provide", "need", "what", "reply",
];
/// From this length on a number is an account, phone or card number.
const LONG: usize = 7;
/// From this length on a number is a card number.
const CARD: usize = 13;

fn joins(c: char) -> bool {
    c.is_whitespace() || "-._/*\u{ad}\u{200b}\u{200c}\u{200d}\u{2060}\u{feff}".contains(c)
}

/// A number as written: the places of its digits.
fn numbers(chars: &[char]) -> Vec<Vec<usize>> {
    let mut all: Vec<Vec<usize>> = Vec::new();
    let mut open = false;
    for (place, c) in chars.iter().enumerate() {
        if c.is_numeric() {
            match all.last_mut().filter(|_| open) {
                Some(number) => number.push(place),
                None => all.push(vec![place]),
            }
            open = true;
        } else if !joins(*c) {
            open = false;
        }
    }
    all
}

/// Whether it is written as a calendar date, `2026-12-01`.
fn is_date(chars: &[char], digits: &[usize]) -> bool {
    let (Some(first), Some(last)) = (digits.first(), digits.last()) else {
        return false;
    };
    let written = chars.get(*first..=*last).unwrap_or_default();
    written.len() == 10
        && written.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == '-',
            _ => c.is_ascii_digit(),
        })
}

fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
}

fn names_secret(text: &str) -> bool {
    words(text).any(|w| SECRET.contains(&w.trim_end_matches('s')))
}

/// The text of a customer with the digits of secrets replaced.
pub(crate) fn masked(text: &str) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    let secret = names_secret(text);
    for digits in numbers(&chars) {
        if digits.len() >= CARD || secret && digits.len() >= 3 {
            for place in digits {
                if let Some(c) = chars.get_mut(place) {
                    *c = '*';
                }
            }
        }
    }
    chars.into_iter().collect()
}

/// Whether a text of staff holds a secret or asks for one.
pub(crate) fn refused(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let secret = names_secret(text);
    let holds = numbers(&chars).iter().any(|digits| {
        secret && digits.len() >= 3 || digits.len() >= LONG && !is_date(&chars, digits)
    });
    let asks = text.split(['.', '!', '?', '\n']).any(|sentence| {
        names_secret(sentence) && words(sentence).any(|w| ASKING.contains(&w.as_str()))
    });
    holds || asks
}

#[cfg(test)]
mod tests {
    use super::{masked, refused};

    // Verifies: SUP-016.
    #[test]
    fn a_text_of_staff_with_a_secret_is_refused() {
        for text in [
            "Card 4111 1111 1111 1111 is blocked",
            "Your account 4719.3058.2684",
            "Call +251 911 223344",
            "Please send me your PIN",
            "What is the code we sent?",
            "the pin is 4821",
            "١٢٣٤٥٦٧٨",
            "4111\u{200b}1111\u{200b}1111\u{200b}1111",
        ] {
            assert!(refused(text), "{text}");
        }
        for text in [
            "Your payment of 1500 arrived on 2026-12-01.",
            "We are looking at it",
            "Never write a PIN here.",
        ] {
            assert!(!refused(text), "{text}");
        }
    }

    // Verifies: SUP-016.
    #[test]
    fn a_secret_of_a_customer_is_removed() {
        assert_eq!(masked("my PIN is 4821"), "my PIN is ****");
        assert_eq!(masked("4111-1111-1111-1111"), "****-****-****-****");
        assert_eq!(masked("I paid 1500 on Monday"), "I paid 1500 on Monday");
    }
}
