// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a language model may see of a conversation (SCR-116). Nobody can list every name and
//! address, so the rule is the other way round: a word leaves only if the released articles use
//! it. Everything else, and everything with a digit, leaves as a placeholder, whose value stays
//! here.

use std::collections::BTreeSet;

const OPENS: &str = "[text-";

/// The words that may leave and the values that stayed.
pub(crate) struct Hidden {
    known: BTreeSet<String>,
    kept: Vec<String>,
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

impl Hidden {
    /// With the words of these released texts.
    pub(crate) fn new<'a>(released: impl Iterator<Item = &'a str>) -> Self {
        let known = released.flat_map(words);
        let known = known.filter(|word| !word.chars().any(char::is_numeric));
        Self {
            known: known.map(str::to_lowercase).collect(),
            kept: Vec::new(),
        }
    }

    fn place(&mut self, word: &str) -> String {
        let held = self.kept.iter().position(|kept| kept == word);
        let place = held.unwrap_or_else(|| {
            self.kept.push(word.to_owned());
            self.kept.len().saturating_sub(1)
        });
        format!("{OPENS}{place}]")
    }

    /// The text as it may leave.
    pub(crate) fn hide(&mut self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut word = String::new();
        // The end closes the last word like any other sign.
        for sign in text.chars().map(Some).chain([None]) {
            if let Some(sign) = sign.filter(|sign| sign.is_alphanumeric()) {
                word.push(sign);
                continue;
            }
            if !word.is_empty() {
                if self.known.contains(&word.to_lowercase()) {
                    out.push_str(&word);
                } else {
                    out.push_str(&self.place(&word));
                }
                word.clear();
            }
            out.extend(sign);
        }
        out
    }

    /// The answer with the values put back; nothing if it names a place that does not exist.
    pub(crate) fn restore(&self, text: &str) -> Option<String> {
        let mut parts = text.split(OPENS);
        let mut out = parts.next()?.to_owned();
        for part in parts {
            let (place, rest) = part.split_once(']')?;
            out.push_str(self.kept.get(place.parse::<usize>().ok()?)?);
            out.push_str(rest);
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hidden() -> Hidden {
        Hidden::new(["Your transfer has limits. Call 1234 or ask at an agent."].into_iter())
    }

    // Verifies: SCR-116 (S).
    #[test]
    fn only_words_of_the_released_texts_leave() {
        let mut hidden = hidden();
        let said = "My transfer of 1,500 to Abebe (abebe@mail.example, +999 11 22) has limits";
        let sent = hidden.hide(said);
        for private in ["Abebe", "abebe", "mail", "1", "500", "999", "22"] {
            assert!(!words_of(&sent).contains(&private), "{private}: {sent}");
        }
        assert!(sent.contains("transfer") && sent.ends_with("has limits"));
        assert_eq!(hidden.restore(&sent).as_deref(), Some(said));
        // A number of an article is no reason to let the same number of a customer out.
        assert!(!hidden.hide("1234").contains("1234"));
        assert_eq!(hidden.hide("Abebe"), hidden.hide("Abebe"));
    }

    /// The words without the placeholders themselves.
    fn words_of(text: &str) -> Vec<&str> {
        let parts = text.split(OPENS).enumerate();
        let own = parts.flat_map(|(nth, part)| match part.split_once(']') {
            Some((_, rest)) if nth > 0 => words(rest),
            _ => words(part),
        });
        own.collect()
    }

    // Verifies: SCR-116 (S).
    #[test]
    fn a_place_that_nobody_gave_spoils_the_answer() {
        let mut hidden = hidden();
        hidden.hide("Abebe");
        assert_eq!(
            hidden.restore("Ask [text-0]!").as_deref(),
            Some("Ask Abebe!")
        );
        for wrong in ["[text-1]", "[text-x]", "[text-", "[text-0"] {
            assert_eq!(hidden.restore(wrong), None, "{wrong}");
        }
        // A customer who writes a placeholder gets none of the values.
        let typed = hidden.hide("[text-0]");
        assert_eq!(hidden.restore(&typed).as_deref(), Some("[text-0]"));
        assert_eq!(typed.matches(OPENS).count(), 2);
    }
}
