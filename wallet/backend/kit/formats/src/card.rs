// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! ISO 8583, the messages of card hosts and switches, in the plain form: four digits of the
//! kind, one or two maps of 64 bits in hexadecimal, and the fields as printable characters.
//!
//! A message can hold the number of a card. It is never shown: [`CardMessage`] prints only which
//! fields it has, and the number, the track and the code are wiped where the caller masks them.

use std::collections::BTreeMap;
use std::fmt;

/// How long a field is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    /// Always this many digits.
    Digits(u16),
    /// Always this many printable characters.
    Text(u16),
    /// Two digits of its length, at most this many characters.
    Short(u16),
    /// Three digits of its length, at most this many characters.
    Long(u16),
}

/// The layout of each field, as the other side describes it.
pub type Fields = &'static [(u8, Layout)];

/// The usual layout of 1987 for the fields that a wallet needs. A host with another layout
/// brings its own table.
pub const PLAIN: Fields = &[
    (2, Layout::Short(19)),
    (3, Layout::Digits(6)),
    (4, Layout::Digits(12)),
    (6, Layout::Digits(12)),
    (7, Layout::Digits(10)),
    (11, Layout::Digits(6)),
    (12, Layout::Digits(6)),
    (13, Layout::Digits(4)),
    (14, Layout::Digits(4)),
    (15, Layout::Digits(4)),
    (18, Layout::Digits(4)),
    (22, Layout::Digits(3)),
    (25, Layout::Digits(2)),
    (32, Layout::Short(11)),
    (37, Layout::Text(12)),
    (38, Layout::Text(6)),
    (39, Layout::Text(2)),
    (41, Layout::Text(8)),
    (42, Layout::Text(15)),
    (43, Layout::Text(40)),
    (48, Layout::Long(999)),
    (49, Layout::Digits(3)),
    (51, Layout::Digits(3)),
    (54, Layout::Long(120)),
    (70, Layout::Digits(3)),
    (90, Layout::Digits(42)),
    (95, Layout::Text(42)),
    (102, Layout::Short(28)),
    (103, Layout::Short(28)),
];

/// What a message asks or answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `0100` or `0200`: may this payment happen?
    Ask,
    /// `0120` or `0220`: it has happened.
    Tell,
    /// `0400` or `0420`: take it back.
    Reverse,
    /// `0800`: about the connection itself.
    Network,
    /// The answer to one of the others, whose third digit is odd.
    Answer,
}

/// Why bytes give no message. It says nothing of their content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardFault {
    /// Of another form, too long or too short.
    Form,
    /// A field that the table does not know.
    Field(u8),
}

/// One message.
#[derive(Clone, PartialEq, Eq)]
pub struct CardMessage {
    kind: [u8; 4],
    fields: BTreeMap<u8, String>,
}

impl fmt::Debug for CardMessage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let fields: Vec<&u8> = self.fields.keys().collect();
        f.debug_struct("CardMessage")
            .field("kind", &self.kind())
            .field("fields", &fields)
            .finish()
    }
}

fn layout(table: Fields, field: u8) -> Option<Layout> {
    let found = table.iter().find(|(number, _)| *number == field);
    found.map(|(_, layout)| *layout)
}

fn fits(layout: Layout, text: &str) -> bool {
    let printable = text.bytes().all(|b| (b' '..=b'~').contains(&b));
    let length = text.len();
    match layout {
        Layout::Digits(n) => length == usize::from(n) && text.bytes().all(|b| b.is_ascii_digit()),
        Layout::Text(n) => length == usize::from(n) && printable,
        Layout::Short(n) | Layout::Long(n) => length <= usize::from(n) && printable,
    }
}

/// The numbers of the fields in a map of 64 bits; the first bit of each map is not a field.
fn numbers(map: u64, from: u8) -> impl Iterator<Item = u8> {
    (1..64_u8).filter_map(move |bit| {
        let set = map.checked_shr(63_u32.checked_sub(bit.into())?)? & 1 == 1;
        set.then_some(from.checked_add(bit)?.checked_add(1)?)
    })
}

fn map_of(text: &str) -> Option<u64> {
    let fits = text
        .bytes()
        .all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b));
    u64::from_str_radix(text, 16).ok().filter(|_| fits)
}

impl CardMessage {
    /// An empty message of this kind, such as `0200`.
    #[must_use]
    pub fn new(kind: [u8; 4]) -> Option<Self> {
        let message = Self {
            kind,
            fields: BTreeMap::new(),
        };
        message.kind().is_some().then_some(message)
    }

    /// What it asks or answers; nothing for a kind that the wallet does not know.
    #[must_use]
    pub const fn kind(&self) -> Option<Kind> {
        match &self.kind {
            b"0100" | b"0200" => Some(Kind::Ask),
            b"0120" | b"0220" => Some(Kind::Tell),
            b"0400" | b"0420" => Some(Kind::Reverse),
            b"0800" => Some(Kind::Network),
            b"0110" | b"0210" | b"0130" | b"0230" | b"0410" | b"0430" | b"0810" => {
                Some(Kind::Answer)
            }
            _ => None,
        }
    }

    /// The value of a field.
    #[must_use]
    pub fn get(&self, field: u8) -> Option<&str> {
        self.fields.get(&field).map(String::as_str)
    }

    /// Sets a field; nothing if it does not fit unchanged.
    #[must_use]
    pub fn with(mut self, table: Fields, field: u8, value: &str) -> Option<Self> {
        fits(layout(table, field)?, value).then_some(())?;
        self.fields.insert(field, value.to_owned());
        Some(self)
    }

    /// The answer to this message: its kind with these fields taken over.
    #[must_use]
    pub fn answer(&self, same: &[u8]) -> Option<Self> {
        let [a, b, c, d] = self.kind;
        let mut answer = Self::new([a, b, c.checked_add(1)?, d])?;
        (answer.kind() == Some(Kind::Answer)).then_some(())?;
        for field in same {
            if let Some(value) = self.fields.get(field) {
                answer.fields.insert(*field, value.clone());
            }
        }
        Some(answer)
    }

    /// Whether an answer belongs to this message: kind, trace number, time, amount and currency.
    #[must_use]
    pub fn is_answered_by(&self, answer: &Self) -> bool {
        let same = |field| self.get(field) == answer.get(field);
        let fits = self.answer(&[]).is_some_and(|own| own.kind == answer.kind);
        fits && self.get(11).is_some() && [4, 7, 11, 37, 41, 49].into_iter().all(same)
    }

    /// The bytes of the message.
    ///
    /// # Errors
    /// A field that the table does not know or that does not fit.
    pub fn write(&self, table: Fields) -> Result<Vec<u8>, CardFault> {
        let (mut first, mut second, mut body) = (0_u64, 0_u64, String::new());
        for (field, value) in &self.fields {
            let fault = CardFault::Field(*field);
            let layout = layout(table, *field).ok_or(fault)?;
            fits(layout, value).then_some(()).ok_or(fault)?;
            let (map, place) = if *field <= 64 {
                (&mut first, 64_u8.checked_sub(*field))
            } else {
                (&mut second, 128_u8.checked_sub(*field))
            };
            *map |= place
                .and_then(|p| 1_u64.checked_shl(p.into()))
                .ok_or(fault)?;
            let mut lengths = String::new();
            match layout {
                Layout::Short(_) => lengths = format!("{:02}", value.len()),
                Layout::Long(_) => lengths = format!("{:03}", value.len()),
                _ => {}
            }
            body.push_str(&lengths);
            body.push_str(value);
        }
        let mut out = self.kind.to_vec();
        if second != 0 {
            first |= 1 << 63;
        }
        out.extend(format!("{first:016X}").bytes());
        if second != 0 {
            out.extend(format!("{second:016X}").bytes());
        }
        out.extend(body.bytes());
        Ok(out)
    }

    /// The message in these bytes; nothing may stand behind its last field.
    ///
    /// # Errors
    /// Another form, or a field that the table does not know.
    pub fn read(bytes: &[u8], table: Fields) -> Result<Self, CardFault> {
        let form = CardFault::Form;
        let text = std::str::from_utf8(bytes).ok().filter(|t| t.is_ascii());
        let mut rest = text.filter(|t| t.len() <= 8_192).ok_or(form)?;
        let mut take = |length: usize| {
            let (taken, after) = rest.split_at_checked(length).ok_or(form)?;
            rest = after;
            Ok::<_, CardFault>(taken)
        };
        let kind = take(4)?.as_bytes().try_into().map_err(|_| form)?;
        let mut message = Self::new(kind).ok_or(form)?;
        let first = map_of(take(16)?).ok_or(form)?;
        let second = if first.checked_shr(63) == Some(1) {
            // A map that is announced and empty would be a second way to write one message.
            map_of(take(16)?).filter(|map| *map != 0).ok_or(form)?
        } else {
            0
        };
        // Bit 65 would announce a third map, which nobody uses.
        if second.checked_shr(63) == Some(1) {
            return Err(CardFault::Field(65));
        }
        for field in numbers(first, 0).chain(numbers(second, 64)) {
            let layout = layout(table, field).ok_or(CardFault::Field(field))?;
            let length = match layout {
                Layout::Digits(n) | Layout::Text(n) => usize::from(n),
                Layout::Short(_) | Layout::Long(_) => {
                    let width = if matches!(layout, Layout::Short(_)) {
                        2
                    } else {
                        3
                    };
                    let length = take(width)?;
                    let digits = length.bytes().all(|b| b.is_ascii_digit());
                    length.parse().ok().filter(|_| digits).ok_or(form)?
                }
            };
            let value = take(length)?;
            fits(layout, value)
                .then_some(())
                .ok_or(CardFault::Field(field))?;
            message.fields.insert(field, value.to_owned());
        }
        rest.is_empty().then_some(message).ok_or(form)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    fn sample() -> CardMessage {
        let fields = [
            (2, "4000000000000002"),
            (3, "000000"),
            (4, "000000001250"),
            (7, "0301100000"),
            (11, "000042"),
            (41, "TERM0001"),
            (49, "978"),
            (102, "XT0001"),
        ];
        let empty = CardMessage::new(*b"0200").unwrap();
        fields.iter().fold(empty, |message, (field, value)| {
            message.with(PLAIN, *field, value).unwrap()
        })
    }

    // Verifies: CNX-058.
    #[test]
    fn a_card_message_is_read_back_the_same_and_never_shows_the_card() {
        let sent = sample();
        let bytes = sent.write(PLAIN).unwrap();
        assert!(bytes.starts_with(b"0200F2200000008080000000000004000000164000000000000002"));
        assert_eq!(CardMessage::read(&bytes, PLAIN).unwrap(), sent);
        assert!(!format!("{sent:?}").contains("4000"));
    }

    #[test]
    fn only_the_answer_to_this_message_fits() {
        let asked = sample();
        let answer = asked.answer(&[4, 7, 11, 37, 41, 49]).unwrap();
        let answer = answer.with(PLAIN, 39, "00").unwrap();
        assert!(asked.is_answered_by(&answer));
        assert_eq!(answer.get(2), None);
        for (field, value) in [(4, "000000009999"), (11, "000043"), (49, "840")] {
            let other = answer.clone().with(PLAIN, field, value).unwrap();
            assert!(!asked.is_answered_by(&other), "{field}");
        }
        assert!(answer.answer(&[]).is_none(), "an answer has no answer");
    }

    #[test]
    fn bytes_of_another_form_are_refused() {
        let good = sample().write(PLAIN).unwrap();
        let mut longer = good.clone();
        longer.push(b'1');
        let shorter = good.get(..good.len().saturating_sub(1)).unwrap().to_vec();
        let text = String::from_utf8(good).unwrap();
        for wrong in [
            longer,
            shorter,
            text.replacen("0200", "0999", 1).into_bytes(),
            text.replacen("164000", "+64000", 1).into_bytes(),
            text.replacen("F220", "f220", 1).into_bytes(),
            b"0800".to_vec(),
            b"080080000000000000000000000000000000".to_vec(),
            Vec::new(),
        ] {
            assert!(CardMessage::read(&wrong, PLAIN).is_err());
        }
        // Field 5 stands in no table.
        let unknown = b"08000800000000000000123456789012";
        assert_eq!(CardMessage::read(unknown, PLAIN), Err(CardFault::Field(5)));
        assert!(sample().with(PLAIN, 4, "12").is_none());
    }
}
