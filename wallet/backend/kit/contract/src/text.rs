// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Texts of a message that have a form but no type in another crate.

use core::fmt;

use kit_class::{Personal, Purpose};
use serde_json::Value;

use crate::wire::{MALFORMED, is_entity_id, texts};
use crate::{Misfit, Wire};

/// The longest text of a person that is read, in characters.
const MAX_PERSONAL: usize = 1000;

/// A text that does not have the form of its type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Malformed;

macro_rules! text_types {
    ($($(#[$meta:meta])* $name:ident($fits:expr);)+) => {
        $(
            $(#[$meta])*
            #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
            pub struct $name(String);

            impl $name {
                /// Reads the text.
                ///
                /// # Errors
                /// `Malformed` for every other form.
                pub fn parse(text: &str) -> Result<Self, Malformed> {
                    let fits: fn(&str) -> bool = $fits;
                    if fits(text) { Ok(Self(text.to_owned())) } else { Err(Malformed) }
                }

                /// The text.
                #[must_use]
                pub fn as_str(&self) -> &str {
                    &self.0
                }
            }

            impl fmt::Display for $name {
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.write_str(&self.0)
                }
            }
        )+

        texts! { $($name)+ }
    };
}

fn sized(text: &str, longest: usize, allowed: impl Fn(u8) -> bool) -> bool {
    (1..=longest).contains(&text.len()) && text.bytes().all(allowed)
}

fn grouped(text: &str, groups: &[usize]) -> bool {
    let parts: Vec<&str> = text.split('-').collect();
    let hex = |part: &&str| {
        part.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    parts
        .iter()
        .map(|part| part.len())
        .eq(groups.iter().copied())
        && parts.iter().all(hex)
}

fn is_decimal(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let (whole, part) = digits.split_once('.').unwrap_or((digits, "0"));
    let numeric = |t: &str, longest| sized(t, longest, |b| b.is_ascii_digit());
    numeric(whole, 19) && numeric(part, 12) && (whole == "0" || !whole.starts_with('0'))
}

fn is_duration(text: &str) -> bool {
    text.split_once(' ').is_some_and(|(number, unit)| {
        sized(number, 9, |b| b.is_ascii_digit())
            && ["ms", "s", "min", "h", "d", "bd"].contains(&unit)
    })
}

fn is_language(text: &str) -> bool {
    let mut parts = text.split('-');
    let first = parts.next().unwrap_or_default();
    (2..=3).contains(&first.len())
        && first.bytes().all(|b| b.is_ascii_lowercase())
        && text.len() <= 35
        && parts.all(|part| sized(part, 8, |b| b.is_ascii_alphanumeric()))
}

text_types! {
    /// A code: 1 to 100 letters, digits and `_ . : / + -`. It has no space, so that no name or
    /// free text fits.
    Code(|t| sized(t, 100, |b| b.is_ascii_alphanumeric() || b"_.:/+-".contains(&b)));
    /// An ID of any entity, where a field can point at several kinds.
    EntityRef(is_entity_id);
    /// A UUID in lower case, such as an idempotency key.
    UuidText(|t| grouped(t, &[8, 4, 4, 4, 12]));
    /// A SHA-256 as 64 characters of lower-case hexadecimal.
    Hash(|t| grouped(t, &[64]));
    /// An opaque text of the server, such as a page token or a version: 1 to 500 characters.
    Token(|t| sized(t, 500, |b| b.is_ascii_alphanumeric() || b"_-.~=".contains(&b)));
    /// A decimal text with at most 12 decimals.
    Decimal(is_decimal);
    /// A number with a unit, such as `90 s` or `2 bd`.
    Duration(is_duration);
    /// A country by the two letters of ISO 3166-1.
    Country(|t| t.len() == 2 && t.bytes().all(|b| b.is_ascii_uppercase()));
    /// A language tag of BCP 47.
    Language(is_language);
    /// Bytes in Base64: signatures, public keys, sealed texts. At most 64 KiB of text.
    Base64(|t| t.len() % 4 == 0
        && sized(t.trim_end_matches('='), 65_536, |b| b.is_ascii_alphanumeric() || b"+/".contains(&b))
        && t.len().saturating_sub(t.trim_end_matches('=').len()) <= 2);
    /// A web address with `https`, without spaces.
    WebAddress(|t| t.starts_with("https://") && sized(t, 2000, |b| b.is_ascii_graphic()));
}

/// A name, number, address or text of a person: 1 to 1,000 characters, without control
/// characters. Shows its content nowhere.
pub type PersonalText = Personal<String>;

/// The reason for which a message reveals personal text: it is sent to the caller.
struct Sending;

impl Purpose for Sending {
    fn name(&self) -> &'static str {
        "send_message"
    }
}

impl Wire for PersonalText {
    fn read(value: Value) -> Result<Self, Misfit> {
        match value {
            Value::String(text)
                if (1..=MAX_PERSONAL).contains(&text.chars().count())
                    && !text.chars().any(char::is_control) =>
            {
                Ok(Self::new(text))
            }
            _ => Err(MALFORMED),
        }
    }

    fn write(&self) -> Value {
        Value::from(self.reveal_for(&Sending).as_str())
    }
}
