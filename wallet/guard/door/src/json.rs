// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Strict JSON: what two readers could take in two ways is refused. With it the typed reading of
//! a request, in which every member must be taken.

use std::fmt::Write as _;

use proofs::Word;

use crate::Fault;

const DEEPEST: usize = 16;

/// One value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A whole number as it was written; there are no fractions on this side.
    Number(String),
    /// A text.
    Text(String),
    /// Items.
    List(Vec<Value>),
    /// Members, no name twice.
    Object(Vec<(String, Value)>),
}

impl Value {
    /// A text.
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }

    /// An object of these members.
    #[must_use]
    pub fn object<const N: usize>(members: [(&str, Self); N]) -> Self {
        let members = members.into_iter().filter(|one| one.1 != Self::Null);
        Self::Object(members.map(|(name, v)| (name.to_owned(), v)).collect())
    }

    /// Writes the value.
    #[must_use]
    pub fn write(&self) -> String {
        match self {
            Self::Null => "null".to_owned(),
            Self::Bool(value) => value.to_string(),
            Self::Number(number) => number.clone(),
            Self::Text(text) => quoted(text),
            Self::List(items) => {
                let items: Vec<_> = items.iter().map(Self::write).collect();
                format!("[{}]", items.join(","))
            }
            Self::Object(members) => {
                let member = |m: &(String, Self)| format!("{}:{}", quoted(&m.0), m.1.write());
                let members: Vec<_> = members.iter().map(member).collect();
                format!("{{{}}}", members.join(","))
            }
        }
    }
}

fn quoted(text: &str) -> String {
    let mut out = String::from('"');
    for one in text.chars() {
        match one {
            '"' | '\\' => out.extend(['\\', one]),
            one if u32::from(one) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(one));
            }
            one => out.push(one),
        }
    }
    out.push('"');
    out
}

/// Reads exactly one value with nothing but space around it.
#[must_use]
pub fn read(bytes: &[u8]) -> Option<Value> {
    let mut reader = Reader(core::str::from_utf8(bytes).ok()?);
    let value = reader.value(0)?;
    reader.space();
    reader.0.is_empty().then_some(value)
}

struct Reader<'a>(&'a str);

impl Reader<'_> {
    fn space(&mut self) {
        self.0 = self.0.trim_start_matches([' ', '\t', '\r', '\n']);
    }

    fn take(&mut self, mark: &str) -> bool {
        self.space();
        let found = self.0.strip_prefix(mark);
        self.0 = found.unwrap_or(self.0);
        found.is_some()
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        let depth = depth.checked_add(1).filter(|d| *d <= DEEPEST)?;
        if self.take("{") {
            let mut members: Vec<(String, Value)> = Vec::new();
            while !self.take("}") {
                if !members.is_empty() && !self.take(",") {
                    return None;
                }
                let name = self.take("\"").then(|| self.string())??;
                if members.iter().any(|one| one.0 == name) || !self.take(":") {
                    return None;
                }
                members.push((name, self.value(depth)?));
            }
            return Some(Value::Object(members));
        }
        if self.take("[") {
            let mut items = Vec::new();
            while !self.take("]") {
                if !items.is_empty() && !self.take(",") {
                    return None;
                }
                items.push(self.value(depth)?);
            }
            return Some(Value::List(items));
        }
        if self.take("\"") {
            return self.string().map(Value::Text);
        }
        for (word, value) in [("true", true), ("false", false)] {
            if self.take(word) {
                return Some(Value::Bool(value));
            }
        }
        if self.take("null") {
            return Some(Value::Null);
        }
        self.number()
    }

    fn string(&mut self) -> Option<String> {
        let mut value = String::new();
        let mut chars = self.0.chars();
        loop {
            match chars.next()? {
                '"' => break,
                '\\' => value.push(match chars.next()? {
                    one @ ('"' | '\\' | '/') => one,
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    'u' => {
                        let hex: String = chars.by_ref().take(4).collect();
                        let fits = hex.len() == 4 && hex.bytes().all(|b| b.is_ascii_hexdigit());
                        char::from_u32(u32::from_str_radix(&hex, 16).ok().filter(|_| fits)?)?
                    }
                    _ => return None,
                }),
                one if one.is_control() => return None,
                one => value.push(one),
            }
        }
        self.0 = chars.as_str();
        Some(value)
    }

    fn number(&mut self) -> Option<Value> {
        self.space();
        let end = self.0.find(|c: char| !c.is_ascii_digit());
        let (digits, rest) = self.0.split_at_checked(end.unwrap_or(self.0.len()))?;
        if digits.is_empty() || (digits != "0" && digits.starts_with('0')) {
            return None;
        }
        self.0 = rest;
        Some(Value::Number(digits.to_owned()))
    }
}

/// A message being read. A member is named as in the definition (`party_id`) and may be written
/// so or as `partyId`; what nobody takes refuses the message.
pub struct Fields(Vec<(String, Value)>);

fn camel(name: &str) -> String {
    let mut parts = name.split('_');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let mut chars = part.chars();
        out.extend(chars.next().map(|c| c.to_ascii_uppercase()));
        out.push_str(chars.as_str());
    }
    out
}

impl Fields {
    /// The message, if the value is an object.
    ///
    /// # Errors
    /// [`Fault::invalid`].
    pub fn of(value: Value) -> Result<Self, Fault> {
        match value {
            Value::Object(members) => Ok(Self(members)),
            _ => Err(Fault::invalid()),
        }
    }

    fn take(&mut self, name: &str) -> Result<Option<Value>, Fault> {
        let other = camel(name);
        let mut found = None;
        let mut twice = false;
        self.0.retain(|(member, value)| {
            let is = member == name || *member == other;
            if is {
                twice |= found.replace(value.clone()).is_some();
            }
            !is
        });
        if twice {
            return Err(Fault::invalid());
        }
        Ok(found.filter(|value| *value != Value::Null))
    }

    /// A text that may be absent.
    ///
    /// # Errors
    /// [`Fault::invalid`] for another kind of value.
    pub fn optional(&mut self, name: &str) -> Result<Option<String>, Fault> {
        match self.take(name)? {
            None => Ok(None),
            Some(Value::Text(text)) => Ok(Some(text)),
            Some(_) => Err(Fault::invalid()),
        }
    }

    /// A text that must be there.
    ///
    /// # Errors
    /// [`Fault::invalid`].
    pub fn string(&mut self, name: &str) -> Result<String, Fault> {
        self.optional(name)?.ok_or_else(Fault::invalid)
    }

    /// A word of the interfaces that must be there.
    ///
    /// # Errors
    /// [`Fault::invalid`].
    pub fn word<W: Word>(&mut self, name: &str) -> Result<W, Fault> {
        word(&self.string(name)?)
    }

    /// A word that may be absent.
    ///
    /// # Errors
    /// [`Fault::invalid`].
    pub fn optional_word<W: Word>(&mut self, name: &str) -> Result<Option<W>, Fault> {
        self.optional(name)?.map(|text| word(&text)).transpose()
    }

    /// Bytes in Base64 that may be absent.
    ///
    /// # Errors
    /// [`Fault::invalid`].
    pub fn optional_bytes(&mut self, name: &str) -> Result<Option<Vec<u8>>, Fault> {
        let text = self.optional(name)?;
        text.map(|text| base64(&text).ok_or_else(Fault::invalid))
            .transpose()
    }

    /// Bytes in Base64 that must be there.
    ///
    /// # Errors
    /// [`Fault::invalid`].
    pub fn bytes(&mut self, name: &str) -> Result<Vec<u8>, Fault> {
        self.optional_bytes(name)?.ok_or_else(Fault::invalid)
    }

    /// Exactly so many bytes.
    ///
    /// # Errors
    /// [`Fault::invalid`].
    pub fn array<const N: usize>(&mut self, name: &str) -> Result<[u8; N], Fault> {
        self.bytes(name)?.try_into().map_err(|_| Fault::invalid())
    }

    /// A whole number, as a number or as a text, that may be absent.
    ///
    /// # Errors
    /// [`Fault::invalid`].
    pub fn optional_number<N: std::str::FromStr>(
        &mut self,
        name: &str,
    ) -> Result<Option<N>, Fault> {
        match self.take(name)? {
            None => Ok(None),
            Some(Value::Text(text) | Value::Number(text)) => {
                let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
                let number = text.parse().ok().filter(|_| digits);
                number.map(Some).ok_or_else(Fault::invalid)
            }
            Some(_) => Err(Fault::invalid()),
        }
    }

    /// A whole number that must be there.
    ///
    /// # Errors
    /// [`Fault::invalid`].
    pub fn number<N: std::str::FromStr>(&mut self, name: &str) -> Result<N, Fault> {
        self.optional_number(name)?.ok_or_else(Fault::invalid)
    }

    /// A message inside that may be absent.
    ///
    /// # Errors
    /// [`Fault::invalid`].
    pub fn optional_message(&mut self, name: &str) -> Result<Option<Self>, Fault> {
        self.take(name)?.map(Self::of).transpose()
    }

    /// A message inside that must be there.
    ///
    /// # Errors
    /// [`Fault::invalid`].
    pub fn message(&mut self, name: &str) -> Result<Self, Fault> {
        self.optional_message(name)?.ok_or_else(Fault::invalid)
    }

    fn items(&mut self, name: &str) -> Result<Vec<Value>, Fault> {
        match self.take(name)? {
            None => Ok(Vec::new()),
            Some(Value::List(items)) => Ok(items),
            Some(_) => Err(Fault::invalid()),
        }
    }

    /// Repeated messages, each read completely.
    ///
    /// # Errors
    /// [`Fault::invalid`].
    pub fn messages<T>(
        &mut self,
        name: &str,
        read: impl Fn(&mut Self) -> Result<T, Fault>,
    ) -> Result<Vec<T>, Fault> {
        let one = |value| Self::of(value)?.all(&read);
        self.items(name)?.into_iter().map(one).collect()
    }

    /// Repeated texts.
    ///
    /// # Errors
    /// [`Fault::invalid`].
    pub fn strings(&mut self, name: &str) -> Result<Vec<String>, Fault> {
        let one = |value| match value {
            Value::Text(text) => Ok(text),
            _ => Err(Fault::invalid()),
        };
        self.items(name)?.into_iter().map(one).collect()
    }

    /// Reads the message and refuses it if a member is left.
    ///
    /// # Errors
    /// What `read` refuses, or [`Fault::invalid`].
    pub fn all<T>(mut self, read: impl FnOnce(&mut Self) -> Result<T, Fault>) -> Result<T, Fault> {
        let value = read(&mut self)?;
        if self.0.is_empty() {
            Ok(value)
        } else {
            Err(Fault::invalid())
        }
    }
}

/// A word of the interfaces.
///
/// # Errors
/// [`Fault::invalid`].
pub fn word<W: Word>(text: &str) -> Result<W, Fault> {
    W::read(text).map_err(|_| Fault::invalid())
}

/// Standard Base64 with padding, in its one spelling.
#[must_use]
pub fn base64(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    let padding = bytes.iter().rev().take_while(|b| **b == b'=').count();
    if !bytes.len().is_multiple_of(4) || padding > 2 {
        return None;
    }
    let mut out = Vec::new();
    let (mut pool, mut bits) = (0_u32, 0_u32);
    for byte in bytes.get(..bytes.len().checked_sub(padding)?)? {
        let value = match byte {
            b'A'..=b'Z' => byte.checked_sub(b'A'),
            b'a'..=b'z' => byte.checked_sub(b'a').and_then(|v| v.checked_add(26)),
            b'0'..=b'9' => byte.checked_sub(b'0').and_then(|v| v.checked_add(52)),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }?;
        pool = ((pool & 0x3f) << 6) | u32::from(value);
        bits = bits.checked_add(6)?;
        if let Some(rest) = bits.checked_sub(8) {
            out.push(u8::try_from((pool >> rest) & 0xff).ok()?);
            pool &= (1_u32 << rest).checked_sub(1)?;
            bits = rest;
        }
    }
    (pool == 0).then_some(out)
}

/// The same, written.
#[must_use]
pub fn to_base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let mut group = [0_u8; 4];
        for (to, from) in group.iter_mut().skip(1).zip(chunk) {
            *to = *from;
        }
        let pool = u32::from_be_bytes(group);
        for (place, shift) in [18_u32, 12, 6, 0].into_iter().enumerate() {
            let letter = usize::try_from((pool >> shift) & 0x3f).unwrap_or(0);
            let used = place <= chunk.len();
            let letter = used.then(|| LETTERS.get(letter)).flatten();
            out.push(letter.map_or('=', |l| char::from(*l)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Fields, base64, read, to_base64};

    // Verifies: ARC-093.
    #[test]
    fn what_two_readers_could_take_in_two_ways_is_refused() {
        for wrong in [
            "{\"a\":1,\"a\":2}",
            "{\"a\":1}x",
            "01",
            "1.5",
            "-1",
            "[1,]",
            "\"\\ud800\"",
        ] {
            assert!(read(wrong.as_bytes()).is_none(), "{wrong}");
        }
        let both = read(br#"{"party_id":"a","partyId":"b"}"#).unwrap();
        assert!(Fields::of(both).unwrap().string("party_id").is_err());
        let left = read(br#"{"partyId":"a","more":1}"#).unwrap();
        assert!(
            Fields::of(left)
                .unwrap()
                .all(|f| f.string("party_id"))
                .is_err()
        );
    }

    // Verifies: ARC-093.
    #[test]
    fn base64_goes_there_and_back() {
        for bytes in [&b""[..], b"a", b"ab", b"abc", b"abcd\xff\x00"] {
            assert_eq!(base64(&to_base64(bytes)).as_deref(), Some(bytes));
        }
        assert!(base64("YQ").is_none());
        assert!(base64("YR==").is_none());
    }
}
