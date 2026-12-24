// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who asks for a change, and the key under which it happens once.

use kit_contract::Code;

/// The name of a module, as the module that placed a hold or blocked an account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleName(String);

/// The text is not the name of a module.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("this is not the name of a module")]
pub struct NotAModule;

impl ModuleName {
    /// Reads a name of 1 to 40 small letters, `-` and `_`, beginning with a letter.
    ///
    /// # Errors
    /// `NotAModule` for every other text.
    pub fn parse(text: &str) -> Result<Self, NotAModule> {
        let fits = (1..=40).contains(&text.len())
            && text.starts_with(|first: char| first.is_ascii_lowercase())
            && text
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || matches!(byte, b'-' | b'_'));
        if fits {
            Ok(Self(text.to_owned()))
        } else {
            Err(NotAModule)
        }
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One intention to change holds. The same intention gets the same answer again and never has a
/// second effect; the same key for something else is refused with `WLT-0007`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Intent {
    /// The module that asks.
    pub module: ModuleName,
    /// The key, unique among all holds of all modules, for example movement and step.
    pub key: Code,
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests may stop")]

    use super::*;

    // Verifies: LED-036.
    #[test]
    fn only_names_of_modules_are_read() {
        assert_eq!(
            ModuleName::parse("card-issuing").unwrap().as_str(),
            "card-issuing"
        );
        for text in ["", "-a", "Movement", "a b", "movement1", &"a".repeat(41)] {
            assert_eq!(ModuleName::parse(text), Err(NotAModule), "{text}");
        }
    }
}
