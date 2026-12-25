// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! PINs, codes, card, account and phone numbers in texts. A customer's secret is removed
//! before the text is stored; a text of staff that holds or asks for one is refused.

/// From this length on a number is an account, phone or card number.
const LONG: usize = 7;
/// From this length on a number is a card number.
const CARD: usize = 13;

fn joins(c: char) -> bool {
    c.is_whitespace() || "-._/*()+,|\\·–—\u{ad}\u{200b}\u{200c}\u{200d}\u{2060}\u{feff}".contains(c)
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

/// The words of one language by which a request for a secret is found. They come from the
/// released text pack; none of them stands in the program.
#[derive(Clone, Debug, Default)]
pub struct SecretWords {
    /// Words after which a number is a secret, in lower case and singular.
    pub secret: Vec<String>,
    /// Words with which somebody is asked for something, in lower case.
    pub asking: Vec<String>,
    /// Words for single digits, in lower case, so that a number cannot be spelled out.
    pub digits: Vec<String>,
}

impl SecretWords {
    fn known(words: Option<&Self>) -> Option<&Self> {
        words.filter(|w| !w.secret.is_empty() && !w.asking.is_empty() && !w.digits.is_empty())
    }

    fn names(&self, text: &str) -> bool {
        words(text).any(|w| self.secret.iter().any(|s| s == w.trim_end_matches('s')))
    }

    /// The text with every word for a digit written as a digit.
    fn spelled(&self, text: &str) -> String {
        let mut out = String::new();
        for part in text.split_inclusive(|c: char| !c.is_alphanumeric()) {
            let word = part.trim_end_matches(|c: char| !c.is_alphanumeric());
            if self.digits.contains(&word.to_lowercase()) {
                out.push('0');
                out.push_str(part.get(word.len()..).unwrap_or_default());
            } else {
                out.push_str(part);
            }
        }
        out
    }

    fn asks(&self, sentence: &str) -> bool {
        self.names(sentence) && words(sentence).any(|w| self.asking.contains(&w))
    }
}

/// The text of a customer with the digits of secrets replaced. In a language without words
/// every number of three digits or more may be a secret.
pub(crate) fn masked(text: &str, known: Option<&SecretWords>) -> String {
    let mut chars: Vec<char> = text.chars().collect();
    let secret = SecretWords::known(known).is_none_or(|w| w.names(text));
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

/// Whether a text of staff, or of the assistant, holds a secret or asks for one. In a
/// language without words nobody can tell, so the text is refused.
pub(crate) fn refused(text: &str, known: Option<&SecretWords>) -> bool {
    let Some(known) = SecretWords::known(known) else {
        return true;
    };
    let chars: Vec<char> = known.spelled(text).chars().collect();
    let secret = known.names(text);
    let holds = numbers(&chars).iter().any(|digits| {
        secret && digits.len() >= 3 || digits.len() >= LONG && !is_date(&chars, digits)
    });
    holds || text.split(['.', '!', '?', '\n']).any(|s| known.asks(s))
}

#[cfg(test)]
mod tests {
    use super::{SecretWords, masked, refused};

    fn english() -> SecretWords {
        let list = |words: &str| words.split(' ').map(str::to_owned).collect();
        SecretWords {
            secret: list("pin password passcode otp cvv cvc code"),
            asking: list("send tell give share enter type confirm provide need what reply"),
            digits: list("zero oh one two three four five six seven eight nine"),
        }
    }

    // Verifies: SUP-016.
    #[test]
    fn a_text_of_staff_with_a_secret_is_refused() {
        for text in [
            "Card 4111 1111 1111 1111 is blocked",
            "Call nine one one two, two three three four",
            "Number (251) 911-22-33",
            "Account ١٢٣ ٤٥٦ ٧٨٩",
            "Your account 4719.3058.2684",
            "Call +251 911 223344",
            "Please send me your PIN",
            "What is the code we sent?",
            "the pin is 4821",
            "١٢٣٤٥٦٧٨",
            "4111\u{200b}1111\u{200b}1111\u{200b}1111",
        ] {
            assert!(refused(text, Some(&english())), "{text}");
        }
        for text in [
            "Your payment of 1500 arrived on 2026-12-01.",
            "We are looking at it",
            "Never write a PIN here.",
        ] {
            assert!(!refused(text, Some(&english())), "{text}");
        }
    }

    // Verifies: SUP-016.
    #[test]
    fn a_secret_of_a_customer_is_removed() {
        assert_eq!(masked("my PIN is 4821", Some(&english())), "my PIN is ****");
        assert_eq!(
            masked("4111-1111-1111-1111", Some(&english())),
            "****-****-****-****"
        );
        assert_eq!(
            masked("I paid 1500 on Monday", Some(&english())),
            "I paid 1500 on Monday"
        );
    }

    // Verifies: SUP-016, SUP-027.
    #[test]
    fn a_language_without_words_is_read_strictly() {
        assert!(refused("Hello", None));
        assert!(refused("Hello", Some(&SecretWords::default())));
        assert_eq!(masked("siri 4821", None), "siri ****");
    }
}
