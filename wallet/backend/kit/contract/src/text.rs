// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Texts of a message that have a form but no type in another crate.

use core::fmt;

use kit_class::{Personal, Purpose};
use serde_json::Value;

use crate::values::is_entity_id;
use crate::wire::MALFORMED;
use crate::{Misfit, Reading, Wire};

/// The longest line of text of a person that is read, in characters.
const MAX_LINE: usize = 1000;

/// The longest text of a person with line breaks that is read, in characters.
const MAX_LINES: usize = 10_000;

/// The most digits in a row that a code can have. A telephone, account or card number has more.
const MAX_DIGITS: usize = 6;

/// A text that does not have the form of its type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Malformed;

/// Text types by the words `shown` and `hidden`: the content of a hidden one stands neither in
/// its `Debug` nor in a `Display`.
macro_rules! text_types {
    ($($(#[$meta:meta])* $show:ident $name:ident($fits:expr);)+) => {
        $(
            $(#[$meta])*
            #[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

            impl Wire for $name {
                fn decode(value: Value, _: Reading) -> Result<Self, Misfit> {
                    let text = value.as_str().ok_or(MALFORMED)?;
                    Self::parse(text).map_err(|_| MALFORMED)
                }

                fn write(&self) -> Value {
                    Value::from(self.as_str())
                }
            }

            text_types! { @$show $name }
        )+
    };
    (@shown $name:ident) => {
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_tuple(stringify!($name)).field(&self.0).finish()
            }
        }
    };
    (@hidden $name:ident) => {
        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_tuple(stringify!($name)).finish_non_exhaustive()
            }
        }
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

fn is_uuid(text: &str) -> bool {
    grouped(text, &[8, 4, 4, 4, 12])
}

/// Whether a text is a code. An ID has a random part in which many digits can stand in a row, so
/// an entity ID and a UUID are allowed between `:` and `/`.
fn is_code(text: &str) -> bool {
    let allowed = |b: u8| b.is_ascii_alphanumeric() || b"_.:/-".contains(&b);
    let few_digits = |part: &str| {
        let mut runs = part.split(|c: char| !c.is_ascii_digit());
        runs.all(|run| run.len() <= MAX_DIGITS) || is_entity_id(part) || is_uuid(part)
    };
    sized(text, 100, allowed) && text.split([':', '/']).all(few_digits)
}

fn is_base64(text: &str, longest: usize) -> bool {
    let content = text.trim_end_matches('=');
    text.len().is_multiple_of(4)
        && sized(content, longest, |b| {
            b.is_ascii_alphanumeric() || b"+/".contains(&b)
        })
        && text.len().saturating_sub(content.len()) <= 2
}

text_types! {
    /// A code: 1 to 100 letters, digits and `_ . : / -`. It has no space and no plus sign, and at
    /// most 6 digits in a row outside an ID, so that no name, free text, telephone number
    /// or account number fits.
    shown Code(is_code);
    /// An ID of any entity, where a field can point at several kinds.
    shown EntityRef(is_entity_id);
    /// A UUID in lower case, such as an idempotency key.
    shown UuidText(is_uuid);
    /// A SHA-256 as 64 characters of lower-case hexadecimal.
    shown Hash(|t| grouped(t, &[64]));
    /// An opaque text of the server, such as a page token or a version: 1 to 500 characters.
    /// Its content is shown nowhere.
    hidden Token(|t| sized(t, 500, |b| b.is_ascii_alphanumeric() || b"_-.~=".contains(&b)));
    /// The signed token of a session: 32 to 4,000 characters of base64url and dots. It is a
    /// secret, and its content is shown nowhere.
    hidden SessionToken(|t| {
        t.len() >= 32 && sized(t, 4000, |b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
    });
    /// A value of a person as the server has masked it, such as `•••• 4821`: 1 to 100
    /// characters, without control characters. Its content is shown nowhere.
    hidden Masked(|t| {
        (1..=100).contains(&t.chars().count()) && !t.chars().any(char::is_control)
    });
    /// A decimal text with at most 12 decimals.
    shown Decimal(is_decimal);
    /// A number with a unit, such as `90 s` or `2 bd`.
    shown Duration(is_duration);
    /// A country by the two letters of ISO 3166-1.
    shown Country(|t| t.len() == 2 && t.bytes().all(|b| b.is_ascii_uppercase()));
    /// A language tag of BCP 47.
    shown Language(is_language);
    /// Bytes in Base64: signatures, public keys, sealed texts. At most 64 KiB of text. Its
    /// content is shown nowhere.
    hidden Base64(|t| is_base64(t, 65_536));
    /// The bytes of one part of a file in Base64: at most 1 MiB. Its content is shown nowhere.
    hidden PartContent(|t| is_base64(t, 1_398_102));
    /// A web address with `https`, without spaces. It can have a secret part, so its content is
    /// shown nowhere.
    hidden WebAddress(|t| t.starts_with("https://") && sized(t, 2000, |b| b.is_ascii_graphic()));
}

impl Base64 {
    /// The bytes that stand for this text.
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        let text = self.as_str().trim_end_matches('=');
        let mut out = Vec::with_capacity(text.len());
        let (mut held, mut bits) = (0_u32, 0_u32);
        for byte in text.bytes() {
            let value = match byte {
                b'A'..=b'Z' => byte.wrapping_sub(b'A'),
                b'a'..=b'z' => byte.wrapping_sub(b'a').wrapping_add(26),
                b'0'..=b'9' => byte.wrapping_sub(b'0').wrapping_add(52),
                b'+' => 62,
                _ => 63,
            };
            held = (held << 6 | u32::from(value)) & 0xffff;
            bits = bits.wrapping_add(6);
            if bits >= 8 {
                bits = bits.wrapping_sub(8);
                let [.., whole] = (held >> bits).to_be_bytes();
                out.push(whole);
            }
        }
        out
    }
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

/// Whether the characters of a personal text are allowed: no control character but, where the
/// text has several lines, a line feed with or without a carriage return before it.
fn is_plain(text: &str, longest: usize, lines: bool) -> bool {
    let kept = if lines {
        text.replace("\r\n", "\n").replace('\n', " ")
    } else {
        text.to_owned()
    };
    (1..=longest).contains(&text.chars().count()) && !kept.chars().any(char::is_control)
}

impl Wire for PersonalText {
    fn decode(value: Value, _: Reading) -> Result<Self, Misfit> {
        match value {
            Value::String(text) if is_plain(&text, MAX_LINE, false) => Ok(Self::new(text)),
            _ => Err(MALFORMED),
        }
    }

    fn write(&self) -> Value {
        Value::from(self.reveal_for(&Sending).as_str())
    }
}

/// A text of a person that can have several lines, such as a note or a reason: 1 to 10,000
/// characters, without control characters other than line breaks. Shows its content nowhere.
#[derive(Clone, PartialEq, Eq)]
pub struct PersonalNote(PersonalText);

impl PersonalNote {
    /// Reads the text; the line breaks stay as they are.
    ///
    /// # Errors
    /// `Malformed` for a longer text or another control character.
    pub fn parse(text: String) -> Result<Self, Malformed> {
        if is_plain(&text, MAX_LINES, true) {
            Ok(Self(Personal::new(text)))
        } else {
            Err(Malformed)
        }
    }

    /// The text, which is revealed only for a purpose.
    #[must_use]
    pub const fn text(&self) -> &PersonalText {
        &self.0
    }
}

impl fmt::Debug for PersonalNote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PersonalNote(..)")
    }
}

impl Wire for PersonalNote {
    fn decode(value: Value, _: Reading) -> Result<Self, Misfit> {
        match value {
            Value::String(text) => Self::parse(text).map_err(|_| MALFORMED),
            _ => Err(MALFORMED),
        }
    }

    fn write(&self) -> Value {
        self.0.write()
    }
}
