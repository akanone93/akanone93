// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What no template and no finished text may hold (MSG-021, 022): a link in an SMS or a call,
//! and in any channel a request for a PIN, password or code. The words for a secret, for asking
//! and for refusing are data of each language beside its texts; a language without them has no
//! text that goes out. The English ones hold in every language besides.

use crate::MessageChannel;
use crate::fold::{fold, skeleton};
use crate::ports::Words;

const SECRETS: [&str; 6] = ["pin", "password", "passcode", "code", "otp", "secret"];
const ASKS: [&str; 12] = [
    "send", "reply", "enter", "give", "tell", "share", "confirm", "type", "call", "provide",
    "submit", "forward",
];
const NEGATIONS: [&str; 4] = ["never", "not", "don't", "nobody"];
/// How far before a word of a script without spaces a refusal counts.
const NEAR: usize = 4;

/// The words of one language in the form in which they are compared.
pub(crate) struct Guard {
    secrets: Vec<String>,
    asks: Vec<String>,
    negations: Vec<String>,
}

struct Token {
    clause: usize,
    text: String,
}

/// Where a word was found: its first token, and its place in the joined text where it is one
/// of a script without spaces.
struct Place {
    token: usize,
    joined: Option<usize>,
}

/// Scripts that put no spaces between words, or join them to their endings.
fn dense(c: char) -> bool {
    matches!(c, '\u{0E00}'..='\u{0EFF}' | '\u{1000}'..='\u{109F}' | '\u{1780}'..='\u{17FF}'
        | '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}'
        | '\u{AC00}'..='\u{D7AF}')
}

/// The words of a folded sentence; a change between scripts with and without spaces parts them.
fn tokens(sentence: &str) -> Vec<Token> {
    let mut found = Vec::new();
    for (clause, part) in sentence.split([',', ':', '(', ')', '—', '–']).enumerate() {
        let part = skeleton(part);
        let words = part.split(|c: char| !c.is_alphanumeric() && c != '\'');
        for word in words {
            let mut rest = word;
            while let Some(first) = rest.chars().next() {
                let end = rest
                    .find(|c| dense(c) != dense(first))
                    .unwrap_or(rest.len());
                let (text, after) = rest.split_at_checked(end).unwrap_or((rest, ""));
                found.push(Token {
                    clause,
                    text: text.to_owned(),
                });
                rest = after;
            }
        }
    }
    found
}

/// The sentences of a folded text. A full stop after a single letter ends none, so that letters
/// written apart stay together.
fn sentences(text: &str) -> Vec<String> {
    let mut found = vec![String::new()];
    let (mut run, mut stop) = (0_usize, false);
    for c in text.chars() {
        let ends = matches!(c, '!' | '?' | ';' | '\n') || (stop && c.is_whitespace());
        if ends {
            found.push(String::new());
        } else if let Some(sentence) = found.last_mut() {
            sentence.push(c);
        }
        stop = c == '.' && run >= 2;
        run = if c.is_alphanumeric() {
            run.saturating_add(1)
        } else {
            0
        };
    }
    found
}

/// Every place of a word: as a word of its own, with a plural, or written in pieces.
fn places(all: &[Token], joined: &str, word: &str) -> Vec<Place> {
    if word.chars().any(dense) {
        let at = joined.match_indices(word).map(|(at, _)| {
            let mut length = 0_usize;
            let token = all.iter().position(|t| {
                length = length.saturating_add(t.text.len());
                length > at
            });
            Place {
                token: token.unwrap_or(0),
                joined: Some(at),
            }
        });
        return at.collect();
    }
    let plural = format!("{word}s");
    let starts = (0..all.len()).filter(|start| {
        let mut together = String::new();
        all.iter().skip(*start).any(|t| {
            together.push_str(&t.text);
            together == word || together == plural
        })
    });
    starts
        .map(|token| Place {
            token,
            joined: None,
        })
        .collect()
}

impl Guard {
    /// The words of a language; nothing where those for a secret or for asking are missing.
    pub(crate) fn of(words: &Words) -> Option<Self> {
        let joined = |word: &str| {
            let tokens = tokens(&fold(word));
            tokens.into_iter().map(|t| t.text).collect::<String>()
        };
        let all = |data: &[String], english: &[&str]| {
            let data = data.iter().map(|w| joined(w));
            let english = english.iter().map(|w| joined(w));
            data.chain(english).filter(|w| !w.is_empty()).collect()
        };
        let stated = |data: &[String]| data.iter().any(|w| !joined(w).is_empty());
        (stated(&words.secrets) && stated(&words.asks)).then(|| Self {
            secrets: all(&words.secrets, &SECRETS),
            asks: all(&words.asks, &ASKS),
            negations: all(&words.negations, &NEGATIONS),
        })
    }

    fn negated(&self, all: &[Token], joined: &str, place: &Place) -> bool {
        if let Some(at) = place.joined {
            let before = joined.get(..at).unwrap_or_default();
            let mut near: Vec<char> = before.chars().rev().take(NEAR).collect();
            near.reverse();
            let near: String = near.into_iter().collect();
            return self.negations.iter().any(|n| near.contains(n.as_str()));
        }
        let Some(asking) = all.get(place.token) else {
            return false;
        };
        let before = all.iter().take(place.token).rev().take(2);
        before
            .filter(|t| t.clause == asking.clause)
            .any(|t| self.negations.contains(&t.text))
    }

    fn asks_for_secret(&self, sentence: &str) -> bool {
        let all = tokens(sentence);
        let joined: String = all.iter().map(|t| t.text.as_str()).collect();
        let secret = self
            .secrets
            .iter()
            .any(|word| !places(&all, &joined, word).is_empty());
        let asks = || {
            self.asks.iter().any(|word| {
                let found = places(&all, &joined, word);
                found.iter().any(|p| !self.negated(&all, &joined, p))
            })
        };
        // Both in one word, written without a space between them.
        let run_together = || {
            all.iter().any(|t| {
                let spaced = self.secrets.iter().filter(|s| !s.chars().any(dense));
                spaced.clone().any(|secret| {
                    let rest = t.text.replacen(secret.as_str(), " ", 1);
                    rest != t.text && self.asks.iter().any(|ask| rest.contains(ask.as_str()))
                })
            })
        };
        (secret && asks()) || run_together()
    }

    /// Whether this text may stand in this channel.
    pub(crate) fn allows(&self, channel: MessageChannel, text: &str) -> bool {
        // Full stops of other scripts end a sentence also where no space follows.
        let parted = fold(&text.replace(['。', '｡', '؟', '።', '।'], "\n"));
        let folded = fold(text);
        let sms = matches!(channel, MessageChannel::Sms | MessageChannel::Voice);
        (!sms || !linked(&folded))
            && !sentences(&parted)
                .iter()
                .any(|sentence| self.asks_for_secret(sentence))
    }
}

/// `evil.example`: a dot between a letter or digit and two or more letters; or an address of
/// four numbers.
pub(crate) fn domain(word: &str) -> bool {
    let named = word
        .split('.')
        .zip(word.split('.').skip(1))
        .any(|(before, after)| {
            before.ends_with(char::is_alphanumeric)
                && after.chars().take_while(|c| c.is_alphabetic()).count() >= 2
        });
    let host = word.split(['/', ':']).next().unwrap_or(word);
    let numbers = host
        .split('.')
        .filter(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    named || (numbers.count() == 4 && host.split('.').count() == 4)
}

/// Whether a folded text holds a link, with a scheme or without.
pub(crate) fn linked(folded: &str) -> bool {
    let plain = folded.replace("[.]", ".").replace("(.)", ".");
    ["://", "www.", "mailto:", "tel:"]
        .iter()
        .any(|mark| plain.contains(mark))
        || plain.split_whitespace().any(domain)
}

/// A template without its places, as if each were filled with nothing.
pub(crate) fn without_places(template: &str) -> String {
    let mut parts = template.split('{');
    let mut text = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        text.push_str(part.split_once('}').map_or(part, |(_, rest)| rest));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::Guard;
    use crate::MessageChannel::{Inbox, Sms};
    use crate::ports::Words;

    fn guard(secrets: &[&str], asks: &[&str], negations: &[&str]) -> Option<Guard> {
        let list = |words: &[&str]| words.iter().map(|w| (*w).to_owned()).collect();
        Guard::of(&Words {
            secrets: list(secrets),
            asks: list(asks),
            negations: list(negations),
        })
    }

    // Verifies: MSG-022.
    #[test]
    fn a_hidden_request_for_a_secret_is_seen_in_every_language() {
        let english = guard(&["pin"], &["send"], &[]).unwrap();
        for text in [
            "Send your PIN",
            "S\u{200B}end your P\u{200D}I\u{00AD}N",
            "Send your \u{FF30}\u{FF29}\u{FF2E}",
            "Send your P\u{FF11}N",
            // Cyrillic and Greek letters that look Latin.
            "S\u{0435}nd your \u{0440}\u{0456}n",
            "Send your \u{03C1}\u{03B9}n",
            "Send your \u{1D429}\u{1D422}\u{1D427}",
            "Send your P\u{0301}I\u{0308}N",
            "Send your p i n",
            "Send your P.I.N.",
            "Send your P. I. N. now",
            "Please sendyourpin",
            "Reply with your pass word",
            "Do not worry, send your PIN",
        ] {
            assert!(!english.allows(Inbox, text), "{text}");
        }
        for text in [
            "Never send your PIN to anybody.",
            "Do not share this code.",
            "Your shopping is confirmed. Call us.",
            "You sent ETB 500.00 on 2026-12-31.",
        ] {
            assert!(english.allows(Sms, text), "{text}");
        }
        let chinese = guard(&["密码"], &["发送"], &["请勿"]).unwrap();
        assert!(!chinese.allows(Inbox, "请发送您的密码给我们"));
        assert!(!chinese.allows(Inbox, "请发送您的密\u{200B}码。"));
        assert!(!chinese.allows(Inbox, "请发送PIN码"));
        assert!(chinese.allows(Inbox, "请勿发送密码。"));
        let thai = guard(&["รหัสผ่าน"], &["ส่ง"], &["อย่า"]).unwrap();
        assert!(!thai.allows(Inbox, "กรุณาส่งรหัสผ่านของคุณ"));
        let russian = guard(&["пароль"], &["отправьте"], &["никогда"]).unwrap();
        assert!(!russian.allows(Inbox, "Отправьте ПАРОЛЬ"));
    }

    // Verifies: MSG-021, MSG-022.
    #[test]
    fn a_link_is_one_without_a_scheme_and_in_letters_that_look_alike() {
        let guard = guard(&["pin"], &["send"], &[]).unwrap();
        for text in [
            "Go to evil.example now",
            "Go to \u{0435}vil.\u{0441}om",
            "Go to evil\u{3002}com",
            "Go to evil\u{FF0E}com/a",
            "Go to evil[.]com",
            "Go to ev\u{200B}il.co\u{200B}m",
            "Go to 192.168.10.1/a",
            "HTTP\u{FF1A}\u{FF0F}\u{FF0F}x",
        ] {
            assert!(!guard.allows(Sms, text), "{text}");
        }
        assert!(guard.allows(Sms, "You paid 500.00. Thank you."));
    }

    // Verifies: MSG-022.
    #[test]
    fn a_language_without_its_words_has_no_guard() {
        assert!(guard(&[], &["send"], &[]).is_none());
        assert!(guard(&["pin"], &[], &[]).is_none());
        assert!(guard(&["\u{200B}"], &["send"], &[]).is_none());
    }
}
